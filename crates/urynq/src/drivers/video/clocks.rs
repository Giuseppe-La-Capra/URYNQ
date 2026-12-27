//! The clock generators and redriver of the HDMI ports of ZynqMP boards, as in
//! `pynq.lib.video.clocks`.
//!
//! They hang off an I2C bus, which each call takes, so that the devices can share it.

use crate::{drivers::iic::AxiIic, Error, Result};

/// An I2C bus master.
pub trait I2cMaster {
    /// Sends `data`; `repeated_start` keeps the bus for the next transfer.
    fn send(&mut self, address: u8, data: &[u8], repeated_start: bool) -> Result<()>;

    /// Fills `data` from the device.
    fn receive(&mut self, address: u8, data: &mut [u8]) -> Result<()>;

    /// Waits until the bus is free.
    fn wait(&mut self) -> Result<()>;
}

impl I2cMaster for AxiIic {
    // As PYNQ, these only fail if no byte at all was moved.
    fn send(&mut self, address: u8, data: &[u8], repeated_start: bool) -> Result<()> {
        AxiIic::send(self, address, data, repeated_start).map(drop)
    }

    fn receive(&mut self, address: u8, data: &mut [u8]) -> Result<()> {
        AxiIic::receive(self, address, data, false).map(drop)
    }

    fn wait(&mut self) -> Result<()> {
        AxiIic::wait(self)
    }
}

/// PYNQ retries failed transfers this many times.
const RETRIES: u32 = 100;

fn retry<T>(mut transfer: impl FnMut() -> Result<T>) -> Result<T> {
    let mut attempts = 0;
    loop {
        match transfer() {
            Err(_) if attempts < RETRIES => attempts += 1,
            result => return result,
        }
    }
}

fn unsupported(reason: impl Into<String>) -> Error {
    Error::Clock(reason.into())
}

/// The TI SNDP159 HDMI redriver and retimer.
#[derive(Debug)]
pub struct Dp159 {
    address: u8,
}

impl Dp159 {
    /// The device at `address`.
    pub fn new(address: u8) -> Self {
        Self { address }
    }

    fn write(&self, iic: &mut impl I2cMaster, register: u8, value: u8) -> Result<()> {
        iic.send(self.address, &[register, value], false)?;
        iic.wait()
    }

    /// Configures the device for a line rate in bits per second.
    pub fn set_clock(&self, iic: &mut impl I2cMaster, line_rate: u64) -> Result<()> {
        // These values come from the Xilinx ZCU104 reference design.
        let values: [(u8, u8); 5] = if line_rate / 1_000_000 > 3400 {
            [(0x09, 0x06), (0x0B, 0x9A), (0x0C, 0x49), (0x0D, 0x00), (0x0A, 0x36)]
        } else {
            [(0x09, 0x06), (0x0B, 0x80), (0x0C, 0x48), (0x0D, 0x00), (0x0A, 0x35)]
        };
        values.iter().try_for_each(|&(register, value)| self.write(iic, register, value))
    }
}

const IDT_XTAL_FREQ: u64 = 40_000_000;
const IDT_FVCO_MAX: u64 = 4_000_000_000;
const IDT_FVCO_MIN: u64 = 3_000_000_000;
const IDT_FOUT_MAX: u64 = 400_000_000;
const IDT_FOUT_MIN: u64 = 8000;
const IDT_FIN_MAX: u64 = 875_000_000;
const IDT_FIN_MIN: u64 = 8000;
const IDT_FPD_MAX: u64 = 128_000;
const IDT_P_MAX: u64 = 1 << 22;
const IDT_M_MAX: u64 = 1 << 24;

/// The divider settings of an IDT 8T49N24x.
#[derive(Debug, PartialEq)]
struct IdtSettings {
    n_int: u32,
    n_frac: u32,
    dsm_int: u32,
    dsm_frac: u32,
    m1: u32,
    pre: u32,
    los: u32,
}

/// The largest output divider that keeps the VCO in range.
fn idt_output_divider(fout: u64) -> Option<u64> {
    const NS1: [u64; 3] = [4, 5, 6];
    let low = IDT_FVCO_MIN.div_ceil(fout);
    let high = IDT_FVCO_MAX / fout;
    let (mut ns2, ns2_max) = if NS1.contains(&high) || NS1.contains(&low) {
        // The second divider is bypassed.
        (0, 0)
    } else {
        (low.div_ceil(NS1[2] * 2), (high / (NS1[0] * 2)).max(1))
    };
    let mut best = None;
    while ns2 <= ns2_max {
        for ns1 in NS1 {
            let divide = if ns2 == 0 { ns1 } else { ns1 * ns2 * 2 };
            if (IDT_FVCO_MIN..=IDT_FVCO_MAX).contains(&(fout * divide)) {
                best = best.max(Some(divide));
            }
        }
        ns2 += 1;
    }
    best
}

fn idt_settings(fin: u64, fout: u64) -> Result<IdtSettings> {
    let divide = idt_output_divider(fout).ok_or_else(|| unsupported(format!("no divider for {fout} Hz")))?;
    let fvco = fout * divide;
    // The divider from the reference crystal.
    let feedback = fvco as f64 / (2 * IDT_XTAL_FREQ) as f64;
    let dsm_int = feedback.floor();
    let ratio = fvco as f64 / fin as f64;
    let (mut min_error, mut m1, mut pre) = (99_999_999.0, 0, 0);
    for p in fin / IDT_FPD_MAX..IDT_P_MAX {
        let m = (p as f64 * ratio).round_ties_even();
        if m >= IDT_M_MAX as f64 {
            break;
        }
        let error = (ratio - m / p as f64).abs();
        if error < min_error {
            (m1, pre, min_error) = (m as u64, p, error);
            if error < 1e-9 {
                break;
            }
        }
    }
    Ok(IdtSettings {
        // Always an integer division.
        n_int: (divide / 2) as u32,
        n_frac: 0,
        dsm_int: dsm_int as u32,
        dsm_frac: ((feedback - dsm_int) * f64::from(1 << 21)).round_ties_even() as u32,
        m1: m1 as u32,
        pre: pre as u32,
        los: ((fvco / 8 / fin) + 3).max(6) as u32,
    })
}

/// A clock generator of the IDT 8T49N24x series.
#[derive(Debug)]
pub struct Idt8t49n24 {
    address: u8,
}

impl Idt8t49n24 {
    /// Finds the device at `address` and sets it up with a free-running clock.
    pub fn new(iic: &mut impl I2cMaster, address: u8) -> Result<Self> {
        let device = Self { address };
        if !device.check_device_id(iic)? {
            return Err(Error::NotFound { kind: "clock generator", name: "IDT 8T49N24x".into() });
        }
        device.enable(iic, false)?;
        for (register, &value) in IDT_SYNTH.iter().enumerate() {
            // Calibration is skipped.
            if register != 0x70 {
                device.write(iic, register as u16, value)?;
            }
        }
        device.enable(iic, true)?;
        Ok(device)
    }

    fn read(&self, iic: &mut impl I2cMaster, register: u16) -> Result<u8> {
        retry(|| {
            let mut data = [0];
            iic.send(self.address, &register.to_be_bytes(), true)?;
            iic.receive(self.address, &mut data)?;
            Ok(data[0])
        })
    }

    fn write(&self, iic: &mut impl I2cMaster, register: u16, value: u8) -> Result<()> {
        let [high, low] = register.to_be_bytes();
        retry(|| iic.send(self.address, &[high, low, value], false))
    }

    /// Writes the bytes of `value` to consecutive registers, the highest first.
    fn write_value(&self, iic: &mut impl I2cMaster, register: u16, bytes: &[u8]) -> Result<()> {
        bytes.iter().zip(register..).try_for_each(|(&byte, at)| self.write(iic, at, byte))
    }

    fn update(&self, iic: &mut impl I2cMaster, register: u16, value: u8, mask: u8) -> Result<()> {
        let data = self.read(iic, register)?;
        self.write(iic, register, (data & !mask) | (value & mask))
    }

    fn check_device_id(&self, iic: &mut impl I2cMaster) -> Result<bool> {
        let mut id = u32::from(self.read(iic, 2)? & 0xF) << 12;
        id |= u32::from(self.read(iic, 3)?) << 4;
        id |= u32::from(self.read(iic, 4)? >> 4);
        Ok(id == 0x0606 || id == 0xFFFF)
    }

    /// Turns the outputs on or off.
    pub fn enable(&self, iic: &mut impl I2cMaster, active: bool) -> Result<()> {
        self.update(iic, 0x70, if active { 0x00 } else { 0x05 }, 0x05)
    }

    /// Makes a clock of `freq` Hz from the crystal. The line rate is not needed by this device.
    pub fn set_clock(&self, iic: &mut impl I2cMaster, freq: u64, _line_rate: u64) -> Result<()> {
        self.configure(iic, IDT_XTAL_FREQ, freq, true)
    }

    fn configure(&self, iic: &mut impl I2cMaster, fin: u64, fout: u64, free_run: bool) -> Result<()> {
        if !(IDT_FIN_MIN..=IDT_FIN_MAX).contains(&fin) {
            return Err(unsupported(format!("input frequency {fin} Hz out of range")));
        }
        if !(IDT_FOUT_MIN..=IDT_FOUT_MAX).contains(&fout) {
            return Err(unsupported(format!("output frequency {fout} Hz out of range")));
        }
        let s = idt_settings(fin, fout)?;
        self.enable(iic, false)?;

        // Reference inputs: bit 4 turns off input 0 and bit 5 input 1.
        self.update(iic, 0x0A, if free_run { 1 << 4 } else { 0 }, 1 << 4)?;
        self.update(iic, 0x0A, 1 << 5, 1 << 5)?;
        if free_run {
            self.update(iic, 0x0A, 0x31, 0x33)?;
            self.update(iic, 0x69, 0x08, 0x08)?;
        } else {
            self.update(iic, 0x0A, 0x20, 0x33)?;
            self.update(iic, 0x69, 0x00, 0x08)?;
        }
        // The low three bytes of a value, the highest first.
        let three = |v: u32, mask: u32| [((v >> 16) & mask) as u8, (v >> 8) as u8, v as u8];
        self.write_value(iic, 0x0B, &three(s.pre, 0x1F))?;
        self.write_value(iic, 0x0E, &three(s.pre, 0x1F))?;
        self.write_value(iic, 0x14, &three(s.m1, 0xFF))?;
        self.write_value(iic, 0x11, &three(s.m1, 0xFF))?;
        self.write_value(iic, 0x71, &three(s.los, 0xFF))?;
        self.write_value(iic, 0x74, &three(s.los, 0xFF))?;
        // VCO.
        self.write_value(iic, 0x25, &[(s.dsm_int >> 8) as u8 & 0x01, s.dsm_int as u8])?;
        self.write_value(iic, 0x28, &three(s.dsm_frac, 0x1F))?;
        // Outputs 2 and 3.
        self.write_value(iic, 0x45, &three(s.n_int, 0x3))?;
        self.write_value(iic, 0x48, &three(s.n_int, 0x3))?;
        let mut frac = s.n_frac.to_be_bytes();
        frac[0] &= 0x0F;
        self.write_value(iic, 0x5B, &frac)?;
        self.write_value(iic, 0x5F, &frac)?;

        self.enable(iic, true)
    }
}

/// The crystal of the Si5324 in Hz.
const SI_XTAL_FREQ: u64 = 114_285_000;
const SI_FOSC_MIN: i128 = 4_850_000_000;
const SI_FOSC_MAX: i128 = 5_670_000_000;
const SI_F3_MIN: i128 = 10_000;
const SI_F3_MAX: i128 = 2_000_000;
const SI_FOUT_MIN: u64 = 2000;
const SI_FOUT_MAX: u64 = 945_000_000;
const SI_N1_HS_MIN: i128 = 6;
const SI_N1_HS_MAX: i128 = 11;
const SI_NC_LS_MIN: i128 = 1;
const SI_NC_LS_MAX: i128 = 0x10_0000;
const SI_N2_HS_MIN: i128 = 4;
const SI_N2_HS_MAX: i128 = 11;
const SI_N2_LS_MIN: i128 = 2;
const SI_N3_MIN: i128 = 1;
const SI_N3_MAX: i128 = 0x08_0000;

/// Division as PYNQ's numpy integers do it: dividing by zero gives zero.
fn div(a: i128, b: i128) -> i128 {
    a.checked_div_euclid(b).unwrap_or(0)
}

fn rem(a: i128, b: i128) -> i128 {
    a.checked_rem_euclid(b).unwrap_or(0)
}

/// The dividers found for one frequency.
#[derive(Clone, Copy, Debug, Default)]
struct SiDividers {
    n1_hs: i128,
    nc_ls: i128,
    n2_hs: i128,
    n2_ls: i128,
    n3: i128,
}

/// The search of PYNQ's `_calc_freq_settings`. Frequencies are in units of 2^-28 Hz.
#[derive(Default)]
struct SiSearch {
    fin: i128,
    fout: i128,
    fosc: i128,
    n1_min: i128,
    n1_max: i128,
    n3_min: i128,
    n3_max: i128,
    n2_ls_min: i128,
    nc_ls_min: i128,
    nc_ls_max: i128,
    now: SiDividers,
}

impl SiSearch {
    /// Approximates `f * 2^-28` with a fraction whose denominator is at most `n3_max`.
    fn rate_approx(&mut self, mut f: i128) {
        let mut h = [0, 1, 0];
        let mut k: [i128; 3] = [1, 0, 0];
        if self.n3_max <= 1 {
            self.now.n3 = 1;
            self.now.n2_ls = f >> 28;
            return;
        }
        let mut n: i128 = 1 << 28;
        for _ in 0..28 {
            if f % 2 != 0 {
                break;
            }
            n /= 2;
            f /= 2;
        }
        let mut d = f;
        for i in 0..64 {
            let a = div(d, n);
            if i != 0 && a == 0 {
                break;
            }
            let mut x = d;
            d = n;
            n = rem(x, n);
            x = a;
            if k[1] * a + k[0] >= self.n3_max {
                x = div(self.n3_max - k[0], k[1]);
                if !(x * 2 >= a || k[1] >= self.n3_max) {
                    break;
                }
            }
            h = [h[1], x * h[1] + h[0], x * h[1] + h[0]];
            k = [k[1], x * k[1] + k[0], x * k[1] + k[0]];
        }
        self.now.n3 = k[1];
        self.now.n2_ls = h[1];
    }

    /// Returns the dividers if they give exactly the frequency asked for, as PYNQ only accepts.
    fn find_n2_ls(&mut self) -> Option<SiDividers> {
        self.rate_approx(div(div(self.fosc, self.fin >> 28), self.now.n2_hs) / 2);
        let c = &mut self.now;
        c.n2_ls *= 2;
        if c.n2_ls < self.n2_ls_min {
            let mut mult = rem(self.n2_ls_min, c.n2_ls);
            if mult == 1 {
                mult += 1;
            }
            c.n2_ls *= mult;
            c.n3 *= mult;
        }
        if c.n3 < self.n3_min {
            let mut mult = rem(self.n3_min, c.n3);
            if mult == 1 {
                mult += 1;
            }
            c.n2_ls *= mult;
            c.n3 *= mult;
            return None;
        }
        let f3 = div(self.fin, c.n3);
        let fosc = f3 * c.n2_hs * c.n2_ls;
        let fout = div(fosc, c.n1_hs * c.nc_ls);
        let in_range = (SI_F3_MIN << 28..=SI_F3_MAX << 28).contains(&f3)
            && (SI_FOSC_MIN << 28..=SI_FOSC_MAX << 28).contains(&fosc)
            && (i128::from(SI_FOUT_MIN) << 28..=i128::from(SI_FOUT_MAX) << 28).contains(&fout);
        (in_range && fout == self.fout).then_some(*c)
    }

    fn find_n2(&mut self) -> Option<SiDividers> {
        (SI_N2_HS_MIN..=SI_N2_HS_MAX).rev().find_map(|n2_hs| {
            self.now.n2_hs = n2_hs;
            self.n2_ls_min = div(self.fosc, (SI_F3_MAX * n2_hs) << 28).max(SI_N2_LS_MIN);
            self.find_n2_ls()
        })
    }

    /// Returns false if no even divider fits.
    fn nc_ls_limits(&mut self) -> bool {
        let n1_hs = self.now.n1_hs;
        self.nc_ls_min = (self.n1_min / n1_hs).max(SI_NC_LS_MIN);
        if self.nc_ls_min > 1 && self.nc_ls_min & 1 == 1 {
            self.nc_ls_min += 1;
        }
        self.nc_ls_max = (self.n1_max / n1_hs).min(SI_NC_LS_MAX);
        if self.nc_ls_max & 1 == 1 {
            self.nc_ls_max -= 1;
        }
        !(self.nc_ls_max * n1_hs < self.n1_min || self.nc_ls_min * n1_hs > self.n1_max)
    }

    fn run(clk_in: u64, clk_out: u64) -> Option<SiDividers> {
        let (clk_in, clk_out) = (i128::from(clk_in), i128::from(clk_out));
        let mut s = SiSearch {
            fin: clk_in << 28,
            fout: clk_out << 28,
            n1_min: (SI_FOSC_MIN / clk_out).max(SI_N1_HS_MIN * SI_NC_LS_MIN),
            n1_max: (SI_FOSC_MAX / clk_out).min(SI_N1_HS_MAX * SI_NC_LS_MAX),
            n3_min: (clk_in / SI_F3_MAX).max(SI_N3_MIN),
            n3_max: (clk_in / SI_F3_MIN).min(SI_N3_MAX),
            ..SiSearch::default()
        };
        (SI_N1_HS_MIN..=SI_N1_HS_MAX).rev().find_map(|n1_hs| {
            s.now.n1_hs = n1_hs;
            if !s.nc_ls_limits() {
                return None;
            }
            // Only the largest divider is tried, as in PYNQ.
            s.fosc = s.fout * n1_hs * s.nc_ls_max;
            s.now.nc_ls = s.nc_ls_max;
            s.find_n2()
        })
    }
}

/// The registers to write, and their values, for the crystal as input.
fn si_registers(d: SiDividers) -> [(u8, u8); 15] {
    let (n1_hs, nc_ls, n2_hs) = (d.n1_hs - 4, d.nc_ls - 1, d.n2_hs - 4);
    let (n2_ls, n3) = (d.n2_ls - 1, d.n3 - 1);
    let byte = |v: i128, shift: u32| (v >> shift) as u8;
    let nibble = |v: i128| ((v & 0x000F_0000) >> 16) as u8;
    [
        (0, 0x54),
        (2, 0x62),
        (11, 0x41),
        (13, 0x2F),
        (25, byte(n1_hs << 5, 0)),
        (31, nibble(nc_ls)),
        (32, byte(nc_ls, 8)),
        (33, byte(nc_ls, 0)),
        (40, byte(n2_hs << 5, 0) | nibble(n2_ls)),
        (41, byte(n2_ls, 8)),
        (42, byte(n2_ls, 0)),
        (46, ((n3 & 0x0007_0000) >> 16) as u8),
        (47, byte(n3, 8)),
        (48, byte(n3, 0)),
        (136, 0x40),
    ]
}

/// The Silicon Labs SI5324C clock generator.
#[derive(Debug)]
pub struct Si5324c {
    address: u8,
}

impl Si5324c {
    /// Finds the device at `address` and sets it up.
    pub fn new(iic: &mut impl I2cMaster, address: u8) -> Result<Self> {
        let device = Self { address };
        let id = u16::from_be_bytes([device.read(iic, 0x86)?, device.read(iic, 0x87)?]);
        if id != 0x0182 {
            return Err(Error::NotFound { kind: "clock generator", name: "SI5324".into() });
        }
        device.enable(iic, false)?;
        for (register, value) in
            [(3, 0x15), (4, 0x92), (6, 0x2F), (10, 0x08), (11, 0x42), (19, 0x23), (137, 0x01)]
        {
            device.write(iic, register, value)?;
        }
        device.enable(iic, true)?;
        Ok(device)
    }

    fn read(&self, iic: &mut impl I2cMaster, register: u8) -> Result<u8> {
        retry(|| {
            let mut data = [0];
            iic.send(self.address, &[register], true)?;
            iic.receive(self.address, &mut data)?;
            Ok(data[0])
        })
    }

    fn write(&self, iic: &mut impl I2cMaster, register: u8, value: u8) -> Result<()> {
        retry(|| iic.send(self.address, &[register, value], false))
    }

    /// Turns the output on or off.
    pub fn enable(&self, iic: &mut impl I2cMaster, active: bool) -> Result<()> {
        let data = self.read(iic, 0x0B)?;
        self.write(iic, 0x0B, (data & !0x01) | u8::from(!active))
    }

    /// Makes a clock of `freq` Hz from the crystal. The line rate is not needed by this device.
    ///
    /// Only frequencies that the dividers make exactly are accepted.
    pub fn set_clock(&self, iic: &mut impl I2cMaster, freq: u64, _line_rate: u64) -> Result<()> {
        self.enable(iic, false)?;
        if !(SI_FOUT_MIN..=SI_FOUT_MAX).contains(&freq) {
            return Err(unsupported(format!("Si5324 output frequency {freq} Hz out of range")));
        }
        let dividers = SiSearch::run(SI_XTAL_FREQ, freq)
            .ok_or_else(|| unsupported(format!("no Si5324 settings for {freq} Hz")))?;
        for (register, value) in si_registers(dividers) {
            self.write(iic, register, value)?;
        }
        self.enable(iic, true)
    }
}

/// The initial configuration of the IDT device, a free-running clock.
#[rustfmt::skip]
const IDT_SYNTH: [u8; 132] = [
    0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFE, 0xEF, 0x00, 0x03, 0x00, 0x31, 0x00,
    0x04, 0x89, 0x00, 0x00, 0x01, 0x00, 0x63, 0xC6, 0x07, 0x00, 0x00, 0x77,
    0x6D, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0x01,
    0x3F, 0x00, 0x28, 0x00, 0x1A, 0xCC, 0xCD, 0x00, 0x01, 0x00, 0x00, 0xD0,
    0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0x08, 0x00, 0x00, 0x0C, 0x00, 0x00,
    0x00, 0x44, 0x44, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x0B,
    0x00, 0x00, 0x0B, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x89, 0x0A, 0x2B, 0x20,
    0x00, 0x00, 0x00, 0x03, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x27, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idt_dividers() {
        let s = idt_settings(IDT_XTAL_FREQ, 148_500_000).unwrap();
        assert_eq!((s.n_int, s.dsm_int, s.dsm_frac), (12, 44, 1_153_434));
        assert_eq!((s.m1, s.pre, s.los), (28512, 320, 14));
    }

    /// The expected values were written by PYNQ's `SI_5324C` for the same frequencies.
    #[test]
    fn si5324_registers_match_pynq() {
        let values = |freq| si_registers(SiSearch::run(SI_XTAL_FREQ, freq).unwrap()).map(|(_, value)| value);
        assert_eq!(values(148_500_000), [84, 98, 65, 47, 160, 0, 0, 3, 224, 126, 143, 0, 29, 194, 64]);
        assert_eq!(values(25_200_000), [84, 98, 65, 47, 224, 0, 0, 19, 224, 131, 63, 0, 29, 194, 64]);
        assert_eq!(values(156_250_000), [84, 98, 65, 47, 160, 0, 0, 3, 192, 146, 123, 0, 29, 194, 64]);
    }
}
