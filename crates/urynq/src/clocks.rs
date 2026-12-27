//! The clocks from the processing system to the programmable logic.

use crate::{hwh::Family, system::System, Design, Error, Mmio, Reg, Result};

/// The largest value of each of the two dividers.
const MAX_DIVISOR: u32 = 63;
/// How far a clock may exceed the requested frequency.
const TOLERANCE: f64 = 0.01;

const ZYNQ_SLCR: u64 = 0xF800_0000;
const ZYNQMP_CRL_APB: u64 = 0xFF5E_0000;
const ZYNQMP_CRF_APB: u64 = 0xFD1A_0000;

/// The registers that control the clocks.
pub(crate) struct Clocks {
    family: Family,
    /// Frequency of the oscillator of the processing system.
    reference_mhz: f64,
    /// `SLCR` or `CRL_APB`.
    low: Mmio,
    /// `CRF_APB`.
    full: Option<Mmio>,
}

fn bits(word: u32, offset: u32, width: u32) -> u32 {
    (word >> offset) & (u32::MAX >> (32 - width))
}

impl Clocks {
    pub(crate) fn new(system: &System, design: &Design) -> Result<Self> {
        let family = design.family()?;
        // As in PYNQ.
        let reference_mhz = match family {
            Family::Zynq => 50.0,
            Family::ZynqMp => 33.333,
        };
        let (low, full) = match family {
            Family::Zynq => (system.registers(ZYNQ_SLCR, 0x200)?, None),
            Family::ZynqMp => {
                (system.registers(ZYNQMP_CRL_APB, 0x100)?, Some(system.registers(ZYNQMP_CRF_APB, 0x100)?))
            }
        };
        Ok(Self { family, reference_mhz, low, full })
    }

    fn control(&self, index: usize) -> Result<Reg> {
        if index > 3 {
            return Err(Error::NotFound { kind: "PL clock", name: index.to_string() });
        }
        self.low.reg(match self.family {
            Family::Zynq => 0x170 + 0x10 * index,
            Family::ZynqMp => 0xC0 + 4 * index,
        })
    }

    /// The frequency of the PLL that a clock with this control register is divided from.
    fn source_mhz(&self, control: u32) -> Result<f64> {
        let unusable = |reason| Err(Error::Clock(format!("the source of the clock {reason}")));
        let mhz = match (self.family, &self.full) {
            (Family::ZynqMp, Some(full)) => {
                let (pll, divisor) = match bits(control, 0, 3) {
                    0 => (self.low.read(0x20)?, 1),
                    2 => (self.low.read(0x30)?, 1),
                    3 => (full.read(0x2C)?, bits(full.read(0x4C)?, 8, 6)),
                    _ => return unusable("is not a PLL"),
                };
                if bits(pll, 20, 3) != 0 {
                    return unusable("does not run from the oscillator");
                }
                if divisor == 0 {
                    return unusable("is divided by zero");
                }
                let halved = f64::from(1 + bits(pll, 16, 1));
                self.reference_mhz * f64::from(bits(pll, 8, 7)) / halved / f64::from(divisor)
            }
            _ => {
                let pll = match bits(control, 4, 2) {
                    2 => 0x100,
                    3 => 0x104,
                    _ => 0x108,
                };
                self.reference_mhz * f64::from(bits(self.low.read(pll)?, 12, 7))
            }
        };
        if mhz <= 0.0 {
            return unusable("is stopped");
        }
        Ok(mhz)
    }

    /// The frequency of the processor cores, as PYNQ's `get_cpu_mhz`.
    pub(crate) fn cpu(&self) -> Result<f64> {
        let (control, pll) = match (self.family, &self.full) {
            (Family::ZynqMp, Some(full)) => {
                let control = full.read(0x60)?;
                let pll = match bits(control, 0, 3) {
                    0 => 0x20,
                    2 => 0x2C,
                    3 => 0x38,
                    _ => return Err(Error::Clock("the processor runs from an unknown source".into())),
                };
                (control, full.read(pll)?)
            }
            _ => {
                let control = self.low.read(0x120)?;
                let pll = match bits(control, 4, 2) {
                    2 => 0x104,
                    3 => 0x108,
                    _ => 0x100,
                };
                (control, self.low.read(pll)?)
            }
        };
        let divisor = bits(control, 8, 6);
        if divisor == 0 {
            return Err(Error::Clock("the processor clock is divided by zero".into()));
        }
        let mhz = match self.family {
            Family::ZynqMp => {
                if bits(pll, 20, 3) != 0 {
                    return Err(Error::Clock("the processor PLL does not run from the oscillator".into()));
                }
                self.reference_mhz * f64::from(bits(pll, 8, 7)) / f64::from(1 + bits(pll, 16, 1))
            }
            Family::Zynq => self.reference_mhz * f64::from(bits(pll, 12, 7)),
        };
        Ok(mhz / f64::from(divisor))
    }

    /// Positions of the two dividers.
    fn divisor_offsets(&self) -> [u32; 2] {
        match self.family {
            Family::Zynq => [8, 20],
            Family::ZynqMp => [8, 16],
        }
    }

    /// The current frequency.
    pub(crate) fn get(&self, index: usize) -> Result<f64> {
        let control = self.control(index)?.read();
        let [a, b] = self.divisor_offsets().map(|offset| bits(control, offset, 6));
        if a == 0 || b == 0 {
            return Err(Error::Clock(format!("PL clock {index} is divided by zero")));
        }
        Ok(self.source_mhz(control)? / f64::from(a * b))
    }

    /// Sets the frequency, starts the clock and returns the frequency it really has.
    pub(crate) fn set(&self, index: usize, mhz: f64) -> Result<f64> {
        let register = self.control(index)?;
        let old = register.read();
        let source = self.source_mhz(old)?;
        let divisors = divisors(source, mhz)?;
        let mut new = old;
        for (offset, divisor) in self.divisor_offsets().into_iter().zip(divisors) {
            new = (new & !(0x3F << offset)) | (divisor << offset);
        }
        if self.family == Family::ZynqMp {
            new |= 1 << 24;
        }
        register.write(new);
        let actual = source / f64::from(divisors[0] * divisors[1]);
        if (actual - mhz).abs() > TOLERANCE * mhz {
            log::warn!("PL clock {index} is {actual:.3} MHz instead of {mhz:.3} MHz");
        }
        Ok(actual)
    }
}

/// The dividers that get closest to `wanted` without exceeding it by more than the tolerance.
fn divisors(source: f64, wanted: f64) -> Result<[u32; 2]> {
    if !wanted.is_finite() || wanted <= 0.0 {
        return Err(Error::Clock(format!("{wanted} MHz is not a frequency")));
    }
    // From slow to fast, so that the slower of two equally close frequencies wins.
    let products: std::collections::BTreeMap<u32, [u32; 2]> =
        (1..=MAX_DIVISOR).flat_map(|a| (1..=MAX_DIVISOR).map(move |b| (a * b, [a, b]))).collect();
    let mhz = |product: &u32| source / f64::from(*product);
    let closest = products.iter().rev().min_by(|(a, _), (b, _)| {
        let distance = |product| (mhz(product) - wanted).abs();
        distance(a).total_cmp(&distance(b))
    });
    let allowed = closest.filter(|(product, _)| mhz(product) <= wanted * (1.0 + TOLERANCE));
    let chosen = allowed.or_else(|| products.iter().find(|(product, _)| mhz(product) <= wanted));
    chosen
        .map(|(_, pair)| *pair)
        .ok_or_else(|| Error::Clock(format!("{wanted} MHz is too slow; the source runs at {source:.3} MHz")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{load::tests::design, system::tests::simulated};

    #[test]
    fn dividers() {
        let mhz = |source, wanted| divisors(source, wanted).map(|[a, b]| source / f64::from(a * b)).unwrap();
        assert_eq!(mhz(1000.0, 100.0), 100.0);
        assert_eq!(mhz(1500.0, 499.995), 500.0);
        // 750 MHz is closest but far too fast.
        assert_eq!(mhz(1500.0, 700.0), 500.0);
        assert_eq!(mhz(1000.0, 5000.0), 1000.0);
        assert!(divisors(1000.0, 0.1).is_err());
        assert!(divisors(1000.0, f64::NAN).is_err());
        assert!(divisors(1000.0, 0.0).is_err());
    }

    #[test]
    fn zynqmp_registers() {
        let system = simulated("clocks");
        let clocks = Clocks::new(&system, &design()).unwrap();
        // IOPLL: multiplied by 90, halved. The same settings as on the ZCU216.
        system.registers(ZYNQMP_CRL_APB + 0x20, 4).unwrap().write(0, 90 << 8 | 1 << 16).unwrap();
        assert!(clocks.get(1).is_err());
        let actual = clocks.set(1, 100.0).unwrap();
        assert!((actual - 100.0).abs() < 0.01, "{actual}");
        assert!((clocks.get(1).unwrap() - actual).abs() < 1e-9);
        let control = system.registers(ZYNQMP_CRL_APB + 0xC4, 4).unwrap().read(0).unwrap();
        assert_eq!(bits(control, 24, 1), 1);
        assert_eq!(bits(control, 8, 6) * bits(control, 16, 6), 15);
        assert!(clocks.set(4, 100.0).is_err());
        // APLL multiplied by 72, divided by 2 for the cores.
        system.registers(ZYNQMP_CRF_APB + 0x20, 4).unwrap().write(0, 72 << 8).unwrap();
        system.registers(ZYNQMP_CRF_APB + 0x60, 4).unwrap().write(0, 2 << 8).unwrap();
        assert!((clocks.cpu().unwrap() - 33.333 * 36.0).abs() < 1e-9);
    }
}
