//! A driver for an IP of your own: the counterpart of a PYNQ `DefaultIP` subclass with `bindto`.
//!
//! Replace the type in `BINDS`, the interface name and the registers with those of your IP. The test
//! at the bottom shows how to check a driver without hardware.

use urynq::{Driver, Ip, Mmio, Reg, Result};

/// The registers of the IP, in its `s_axi` interface.
const CONTROL: usize = 0x00;
const VERSION: usize = 0x04;

pub struct MyIp {
    control: Reg,
    version: Reg,
    /// Keeps the IP in use while the driver exists, and the window mapped.
    _registers: Mmio,
    _ip: Ip,
}

impl Driver for MyIp {
    /// `vendor:library:name` or `vendor:library:name:version`, as in PYNQ's `bindto`.
    const BINDS: &'static [&'static str] = &["example.org:user:my_ip:1.0"];

    fn new(ip: Ip) -> Result<Self> {
        let registers = ip.mmio("s_axi")?;
        // Resolving the registers once makes each later access a single load or store.
        Ok(Self {
            control: registers.reg(CONTROL)?,
            version: registers.reg(VERSION)?,
            _registers: registers,
            _ip: ip,
        })
    }
}

impl MyIp {
    pub fn start(&mut self) -> Result<()> {
        self.control.write(1);
        Ok(())
    }

    pub fn version(&self) -> u32 {
        self.version.read()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use urynq::{Design, Overlay};

    /// A handoff file with only what the driver needs. A real one, exported by Vivado, works too:
    /// `Design::from_file("design.hwh")`.
    const DESIGN: &str = r#"<?xml version="1.0"?>
<EDKSYSTEM>
  <SYSTEMINFO NAME="test" DEVICE="xczu49dr"/>
  <MODULES>
    <MODULE FULLNAME="/ps" INSTANCE="ps" MODTYPE="zynq_ultra_ps_e" VLNV="xilinx.com:ip:zynq_ultra_ps_e:3.5">
      <MEMORYMAP>
        <MEMRANGE INSTANCE="my_ip_0" MEMTYPE="REGISTER" BASEVALUE="0xA0000000" HIGHVALUE="0xA0000FFF"
                  MASTERBUSINTERFACE="M_AXI_HPM0_FPD" SLAVEBUSINTERFACE="s_axi"/>
      </MEMORYMAP>
    </MODULE>
    <MODULE FULLNAME="/my_ip_0" INSTANCE="my_ip_0" VLNV="example.org:user:my_ip:1.0"/>
  </MODULES>
</EDKSYSTEM>"#;

    #[test]
    fn starts() {
        // Registers are ordinary memory here: they start at zero and keep what is written.
        let overlay = Overlay::simulated(DESIGN.parse::<Design>().unwrap());
        let mut ip: MyIp = overlay.ip("my_ip_0").unwrap();
        ip.start().unwrap();
        assert_eq!(ip.control.read(), 1);
        assert_eq!(ip.version(), 0);
    }
}
