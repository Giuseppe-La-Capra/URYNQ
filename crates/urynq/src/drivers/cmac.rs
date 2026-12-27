//! Driver for the UltraScale+ 100G Ethernet subsystem, as in `pynq.lib.cmac`.
//!
//! The registers are reached by the names that PYNQ's `register_map` uses: see [`REGISTERS`].
//!
//! ```no_run
//! use urynq::{drivers::cmac::Cmac, Overlay};
//!
//! // SAFETY: PYNQ has loaded this design, and nothing else is using it.
//! let overlay = unsafe { Overlay::attach("design.hwh")? };
//! let mut cmac: Cmac = overlay.ip("cmac_usplus_0")?;
//! cmac.start()?;
//! println!("{} packets received", cmac.stats(true)?.rx.packets);
//! # Ok::<(), urynq::Error>(())
//! ```

use std::{thread, time::Duration};

use crate::{Driver, Error, Ip, Mmio, Result};

/// The registers of the subsystem: name, offset in bytes and width in bits.
pub const REGISTERS: &[(&str, usize, u32)] = &[
    ("gt_reset_reg", 0x000, 32),
    ("reset_reg", 0x004, 32),
    ("conf_tx", 0x00c, 32),
    ("conf_rx", 0x014, 32),
    ("core_mode", 0x020, 32),
    ("version", 0x024, 32),
    ("gt_loopback", 0x090, 32),
    ("stat_tx_status", 0x200, 32),
    ("stat_rx_status", 0x204, 32),
    ("stat_status", 0x208, 32),
    ("stat_rx_block_lock", 0x20c, 32),
    ("stat_rx_lane_sync", 0x210, 32),
    ("stat_rx_lane_sync_err", 0x214, 32),
    ("stat_cycle_count", 0x2b8, 64),
    ("stat_tx_total_packets", 0x500, 64),
    ("stat_tx_total_good_packets", 0x508, 64),
    ("stat_tx_total_bytes", 0x510, 64),
    ("stat_tx_total_good_bytes", 0x518, 64),
    ("stat_tx_total_packets_64B", 0x520, 64),
    ("stat_tx_total_packets_65_127B", 0x528, 64),
    ("stat_tx_total_packets_128_255B", 0x530, 64),
    ("stat_tx_total_packets_256_511B", 0x538, 64),
    ("stat_tx_total_packets_512_1023B", 0x540, 64),
    ("stat_tx_total_packets_1024_1518B", 0x548, 64),
    ("stat_tx_total_packets_1519_1522B", 0x550, 64),
    ("stat_tx_total_packets_1523_1548B", 0x558, 64),
    ("stat_tx_total_packets_1549_2047B", 0x560, 64),
    ("stat_tx_total_packets_2048_4095B", 0x568, 64),
    ("stat_tx_total_packets_4096_8191B", 0x570, 64),
    ("stat_tx_total_packets_8192_9215B", 0x578, 64),
    ("stat_tx_total_packets_large", 0x580, 64),
    ("stat_tx_total_packets_small", 0x588, 64),
    ("stat_tx_total_bad_fcs", 0x5b8, 64),
    ("stat_tx_pause", 0x5f0, 64),
    ("stat_tx_user_pause", 0x5f8, 64),
    ("stat_rx_total_packets", 0x608, 64),
    ("stat_rx_total_good_packets", 0x610, 64),
    ("stat_rx_total_bytes", 0x618, 64),
    ("stat_rx_total_good_bytes", 0x620, 64),
    ("stat_rx_total_packets_64B", 0x628, 64),
    ("stat_rx_total_packets_65_127B", 0x630, 64),
    ("stat_rx_total_packets_128_255B", 0x638, 64),
    ("stat_rx_total_packets_256_511B", 0x640, 64),
    ("stat_rx_total_packets_512_1023B", 0x648, 64),
    ("stat_rx_total_packets_1024_1518B", 0x650, 64),
    ("stat_rx_total_packets_1519_1522B", 0x658, 64),
    ("stat_rx_total_packets_1523_1548B", 0x660, 64),
    ("stat_rx_total_packets_1549_2047B", 0x668, 64),
    ("stat_rx_total_packets_2048_4095B", 0x670, 64),
    ("stat_rx_total_packets_4096_8191B", 0x678, 64),
    ("stat_rx_total_packets_8192_9215B", 0x680, 64),
    ("stat_rx_total_packets_large", 0x688, 64),
    ("stat_rx_total_packets_small", 0x690, 64),
    ("stat_rx_total_packets_undersize", 0x698, 64),
    ("stat_rx_total_packets_fragmented", 0x6a0, 64),
    ("stat_rx_total_packets_oversize", 0x6a8, 64),
    ("stat_rx_total_packets_toolong", 0x6b0, 64),
    ("stat_rx_total_packets_jabber", 0x6b8, 64),
    ("stat_rx_total_bad_fcs", 0x6c0, 64),
    ("stat_rx_packets_bad_fcs", 0x6c8, 64),
    ("stat_rx_stomped_fcs", 0x6d0, 64),
    ("stat_rx_pause", 0x6f8, 64),
    ("stat_rx_user_pause", 0x700, 64),
];

/// Written to take a snapshot of the statistics counters.
const TICK: usize = 0x2b0;

/// How often, and how far apart, [`Cmac::start`] looks for an aligned receive channel.
const ALIGN_TRIES: u32 = 5;
const ALIGN_WAIT: Duration = Duration::from_millis(100);

/// The bit of `stat_rx_status` that says the receive channel is aligned.
const RX_ALIGNED: u64 = 1 << 1;

/// Statistics of the CMAC, as PYNQ's `getStats`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CmacStats {
    /// The `stat_cycle_count` register.
    pub cycle_count: u64,
    /// The transmit path.
    pub tx: TxStats,
    /// The receive path.
    pub rx: RxStats,
}

/// Counters of the transmit path.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TxStats {
    /// The `stat_tx_total_packets` register.
    pub packets: u64,
    /// The `stat_tx_total_good_packets` register.
    pub good_packets: u64,
    /// The `stat_tx_total_bytes` register.
    pub bytes: u64,
    /// The `stat_tx_total_good_bytes` register.
    pub good_bytes: u64,
    /// The `stat_tx_total_packets_large` register.
    pub packets_large: u64,
    /// The `stat_tx_total_packets_small` register.
    pub packets_small: u64,
    /// The `stat_tx_total_bad_fcs` register.
    pub bad_fcs: u64,
    /// The `stat_tx_pause` register.
    pub pause: u64,
    /// The `stat_tx_user_pause` register.
    pub user_pause: u64,
}

/// Counters of the receive path.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RxStats {
    /// The `stat_rx_total_packets` register.
    pub packets: u64,
    /// The `stat_rx_total_good_packets` register.
    pub good_packets: u64,
    /// The `stat_rx_total_bytes` register.
    pub bytes: u64,
    /// The `stat_rx_total_good_bytes` register.
    pub good_bytes: u64,
    /// The `stat_rx_total_packets_large` register.
    pub packets_large: u64,
    /// The `stat_rx_total_packets_small` register.
    pub packets_small: u64,
    /// The `stat_rx_total_packets_undersize` register.
    pub packets_undersize: u64,
    /// The `stat_rx_total_packets_fragmented` register.
    pub packets_fragmented: u64,
    /// The `stat_rx_total_packets_oversize` register.
    pub packets_oversize: u64,
    /// The `stat_rx_total_packets_toolong` register.
    pub packets_toolong: u64,
    /// The `stat_rx_total_packets_jabber` register.
    pub packets_jabber: u64,
    /// The `stat_rx_total_bad_fcs` register.
    pub bad_fcs: u64,
    /// The `stat_rx_packets_bad_fcs` register.
    pub packets_bad_fcs: u64,
    /// The `stat_rx_stomped_fcs` register.
    pub stomped_fcs: u64,
    /// The `stat_rx_pause` register.
    pub pause: u64,
    /// The `stat_rx_user_pause` register.
    pub user_pause: u64,
}

/// Driver for the UltraScale+ Integrated 100 Gigabit Ethernet Subsystem.
#[derive(Debug)]
pub struct Cmac {
    mmio: Mmio,
    path: String,
    _ip: Ip,
}

impl Driver for Cmac {
    const BINDS: &'static [&'static str] = &["xilinx.com:ip:cmac_usplus:3.1"];

    fn new(ip: Ip) -> Result<Self> {
        Ok(Self { mmio: ip.mmio_at(0)?, path: ip.module().path.clone(), _ip: ip })
    }
}

impl Cmac {
    /// Reads the register called `name` in [`REGISTERS`].
    pub fn read_register(&self, name: &str) -> Result<u64> {
        let (offset, width) = register(name)?;
        let low = u64::from(self.mmio.read(offset)?);
        if width <= 32 {
            return Ok(low);
        }
        Ok(u64::from(self.mmio.read(offset + 4)?) << 32 | low)
    }

    /// Writes the register called `name` in [`REGISTERS`].
    pub fn write_register(&mut self, name: &str, value: u64) -> Result<()> {
        let (offset, width) = register(name)?;
        self.mmio.write(offset, value as u32)?;
        if width > 32 {
            self.mmio.write(offset + 4, (value >> 32) as u32)?;
        }
        Ok(())
    }

    /// Brings up the core: enables reception, and then transmission once the receive channel is
    /// aligned. Fails if it is not aligned within half a second.
    pub fn start(&mut self) -> Result<()> {
        self.write_register("conf_rx", 1)?;
        self.write_register("conf_tx", 0x10)?;
        for _ in 0..ALIGN_TRIES {
            thread::sleep(ALIGN_WAIT);
            if self.read_register("stat_rx_status")? & RX_ALIGNED != 0 {
                return self.write_register("conf_tx", 1);
            }
        }
        Err(Error::Unsupported(format!("{}: receive channel not aligned", self.path)))
    }

    /// Whether the near-end PMA loopback is enabled: the `gt_loopback` register is not zero.
    pub fn internal_loopback(&self) -> Result<bool> {
        Ok(self.read_register("gt_loopback")? != 0)
    }

    /// Enables or disables the near-end PMA loopback.
    pub fn set_internal_loopback(&mut self, enabled: bool) -> Result<()> {
        self.write_register("gt_loopback", u64::from(enabled))
    }

    /// Resets the transmit path, the receive path, or the gigabit transceivers, which resets the full
    /// core. PYNQ's default is only the transceivers.
    pub fn reset(&mut self, tx: bool, rx: bool, gt: bool) -> Result<()> {
        for (wanted, bit) in [(tx, 30), (rx, 31)] {
            if wanted {
                self.set_bit("reset_reg", bit, true)?;
                self.set_bit("reset_reg", bit, false)?;
            }
        }
        if gt {
            self.set_bit("gt_reset_reg", 0, true)?;
        }
        Ok(())
    }

    /// Copies all statistics counters into their registers, as PYNQ's `copyStats`.
    pub fn copy_stats(&mut self) -> Result<()> {
        self.mmio.write(TICK, 1)
    }

    /// Reads the statistics, after copying the counters if `update` is set.
    pub fn stats(&mut self, update: bool) -> Result<CmacStats> {
        if update {
            self.copy_stats()?;
        }
        let read = |name: &str| self.read_register(name);
        Ok(CmacStats {
            cycle_count: read("stat_cycle_count")?,
            tx: TxStats {
                packets: read("stat_tx_total_packets")?,
                good_packets: read("stat_tx_total_good_packets")?,
                bytes: read("stat_tx_total_bytes")?,
                good_bytes: read("stat_tx_total_good_bytes")?,
                packets_large: read("stat_tx_total_packets_large")?,
                packets_small: read("stat_tx_total_packets_small")?,
                bad_fcs: read("stat_tx_total_bad_fcs")?,
                pause: read("stat_tx_pause")?,
                user_pause: read("stat_tx_user_pause")?,
            },
            rx: RxStats {
                packets: read("stat_rx_total_packets")?,
                good_packets: read("stat_rx_total_good_packets")?,
                bytes: read("stat_rx_total_bytes")?,
                good_bytes: read("stat_rx_total_good_bytes")?,
                packets_large: read("stat_rx_total_packets_large")?,
                packets_small: read("stat_rx_total_packets_small")?,
                packets_undersize: read("stat_rx_total_packets_undersize")?,
                packets_fragmented: read("stat_rx_total_packets_fragmented")?,
                packets_oversize: read("stat_rx_total_packets_oversize")?,
                packets_toolong: read("stat_rx_total_packets_toolong")?,
                packets_jabber: read("stat_rx_total_packets_jabber")?,
                bad_fcs: read("stat_rx_total_bad_fcs")?,
                packets_bad_fcs: read("stat_rx_packets_bad_fcs")?,
                stomped_fcs: read("stat_rx_stomped_fcs")?,
                pause: read("stat_rx_pause")?,
                user_pause: read("stat_rx_user_pause")?,
            },
        })
    }

    fn set_bit(&mut self, name: &str, bit: u32, set: bool) -> Result<()> {
        let value = self.read_register(name)?;
        let mask = 1 << bit;
        self.write_register(name, if set { value | mask } else { value & !mask })
    }
}

fn register(name: &str) -> Result<(usize, u32)> {
    REGISTERS
        .iter()
        .find(|register| register.0 == name)
        .map(|&(_, offset, width)| (offset, width))
        .ok_or_else(|| Error::NotFound { kind: "register", name: name.into() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Design, Overlay};

    const DESIGN: &str = r#"<?xml version="1.0"?>
<EDKSYSTEM>
  <SYSTEMINFO NAME="demo" DEVICE="xczu28dr" BOARD="none"/>
  <MODULES>
    <MODULE FULLNAME="/ps" INSTANCE="ps" MODTYPE="zynq_ultra_ps_e" VLNV="xilinx.com:ip:zynq_ultra_ps_e:3.3">
      <MEMORYMAP>
        <MEMRANGE INSTANCE="cmac" MEMTYPE="REGISTER" BASEVALUE="0xA0000000" HIGHVALUE="0xA000FFFF"
                  MASTERBUSINTERFACE="M_AXI_HPM0_FPD" SLAVEBUSINTERFACE="s_axi"/>
      </MEMORYMAP>
    </MODULE>
    <MODULE FULLNAME="/cmac" INSTANCE="cmac" VLNV="xilinx.com:ip:cmac_usplus:3.1"/>
  </MODULES>
</EDKSYSTEM>"#;

    #[test]
    fn starts_resets_and_reads_statistics() {
        let overlay = Overlay::simulated(DESIGN.parse::<Design>().unwrap());
        let mut cmac: Cmac = overlay.ip("cmac").unwrap();
        assert!(cmac.start().is_err());
        cmac.write_register("stat_rx_status", 2).unwrap();
        cmac.start().unwrap();
        assert_eq!(cmac.read_register("conf_tx").unwrap(), 1);

        cmac.reset(true, false, true).unwrap();
        assert_eq!(cmac.mmio.read(0).unwrap(), 1);
        assert_eq!(cmac.mmio.read(4).unwrap(), 0);
        cmac.set_internal_loopback(true).unwrap();
        assert!(cmac.internal_loopback().unwrap());

        cmac.write_register("stat_rx_total_packets", 0x1_0000_0002).unwrap();
        let stats = cmac.stats(true).unwrap();
        assert_eq!(stats.rx.packets, 0x1_0000_0002);
        assert_eq!(cmac.mmio.read(TICK).unwrap(), 1);
        assert!(cmac.read_register("nothing").is_err());
    }
}
