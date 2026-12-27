//! Driver for the AXI4-Stream switch, as in `pynq.lib.axiswitch`.
//!
//! The switch is set through its AXI4-Lite registers. Each manager port (an output) has a register that
//! selects the subordinate port (an input) it takes data from. A manager that selects the same
//! subordinate as a lower one does not get it. Managers that are not selected are disabled.
//!
//! ```no_run
//! use urynq::{drivers::axiswitch::StreamSwitch, Overlay};
//!
//! // SAFETY: PYNQ has loaded this design, and nothing else is using it.
//! let overlay = unsafe { Overlay::attach("design.hwh")? };
//! let mut switch: StreamSwitch = overlay.ip("axis_switch_0")?;
//! // Manager 0 is disabled, manager 1 takes subordinate 2, and manager 2 takes subordinate 1.
//! switch.set_mi(&[-1, 2, 1])?;
//! # Ok::<(), urynq::Error>(())
//! ```

use crate::{Driver, Error, Ip, Reg, Result};

/// Offset of the first manager select register. Each one is 4 bytes after the last.
const MI_BASE: usize = 0x40;
/// Control register, where writing [`UPDATE`] commits the selects.
const CONTROL: usize = 0x00;
/// Commits the manager selects to the switch.
const UPDATE: u32 = 1 << 1;
/// Select value that disables a manager.
const DISABLED: u32 = 0x8000_0000;

/// Driver for an AXI4-Stream switch.
#[derive(Debug)]
pub struct StreamSwitch {
    control: Reg,
    /// One select register for each manager port.
    selects: Vec<Reg>,
    _ip: Ip,
}

impl Driver for StreamSwitch {
    const BINDS: &'static [&'static str] = &["xilinx.com:ip:axis_switch:1.1"];

    fn new(ip: Ip) -> Result<Self> {
        let slots = usize::try_from(ip.module().parameters.int("NUM_MI")?).unwrap_or(usize::MAX);
        let mmio = ip.mmio("S_AXI_CTRL")?;
        let selects = (0..slots).map(|i| mmio.reg(MI_BASE + 4 * i)).collect::<Result<Vec<_>>>()?;
        Ok(Self { control: mmio.reg(CONTROL)?, selects, _ip: ip })
    }
}

impl StreamSwitch {
    /// The number of manager ports.
    pub fn slots(&self) -> usize {
        self.selects.len()
    }

    /// Routes each manager port to the subordinate port with the same number. Manager 0 takes
    /// subordinate 0, and so on.
    pub fn default(&mut self) {
        let routes: Vec<u32> = (0..self.slots()).map(|i| i as u32).collect();
        self.populate(&routes);
    }

    /// Disables all the manager ports.
    pub fn disable(&mut self) {
        let routes = vec![DISABLED; self.slots()];
        self.populate(&routes);
    }

    /// The select value of each manager port, as the switch holds it. A disabled manager reads as
    /// 2147483648 (0x8000_0000).
    pub fn mi(&self) -> Vec<i64> {
        self.selects.iter().map(|select| i64::from(select.read())).collect()
    }

    /// Routes the manager ports. `config[i]` is the subordinate port that manager `i` takes, and a
    /// negative value disables manager `i`. Managers after the end of `config` are disabled.
    ///
    /// Fails if `config` is empty or longer than the number of manager ports, or if a subordinate port
    /// is too large for a register.
    pub fn set_mi(&mut self, config: &[i64]) -> Result<()> {
        let slots = self.slots();
        if config.is_empty() {
            return Err(Error::Unsupported("the routing needs at least one entry".into()));
        }
        if config.len() > slots {
            return Err(Error::Unsupported(format!(
                "{} entries do not fit in {slots} managers",
                config.len()
            )));
        }
        let mut routes = Vec::with_capacity(slots);
        for &port in config {
            let route = if port < 0 {
                DISABLED
            } else {
                u32::try_from(port)
                    .map_err(|_| Error::Unsupported(format!("subordinate port {port} is too large")))?
            };
            routes.push(route);
        }
        routes.resize(slots, DISABLED);
        self.populate(&routes);
        Ok(())
    }

    /// Writes the selects, then commits them. The switch holds its interfaces in reset for a short time
    /// while it does so.
    fn populate(&mut self, routes: &[u32]) {
        for (select, &route) in self.selects.iter().zip(routes) {
            select.write(route);
        }
        self.control.write(UPDATE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Design, Overlay};

    const DESIGN: &str = r#"<?xml version="1.0"?>
<EDKSYSTEM>
  <SYSTEMINFO NAME="demo" DEVICE="xczu49dr" BOARD="none"/>
  <MODULES>
    <MODULE FULLNAME="/ps" INSTANCE="ps" MODTYPE="zynq_ultra_ps_e" VLNV="xilinx.com:ip:zynq_ultra_ps_e:3.5">
      <MEMORYMAP>
        <MEMRANGE INSTANCE="switch" MEMTYPE="REGISTER" BASEVALUE="0xA0010000" HIGHVALUE="0xA0010FFF"
                  MASTERBUSINTERFACE="M_AXI" SLAVEBUSINTERFACE="S_AXI_CTRL"/>
      </MEMORYMAP>
    </MODULE>
    <MODULE FULLNAME="/switch" INSTANCE="switch" VLNV="xilinx.com:ip:axis_switch:1.1">
      <PARAMETERS><PARAMETER NAME="NUM_MI" VALUE="4"/></PARAMETERS>
    </MODULE>
  </MODULES>
</EDKSYSTEM>"#;

    #[test]
    fn routes_and_disables_managers() {
        let overlay = Overlay::simulated(DESIGN.parse::<Design>().unwrap());
        let mut switch: StreamSwitch = overlay.ip("switch").unwrap();
        assert_eq!(switch.slots(), 4);

        switch.default();
        assert_eq!(switch.mi(), [0, 1, 2, 3]);

        switch.set_mi(&[-1, 2, 1]).unwrap();
        assert_eq!(switch.mi(), [0x8000_0000, 2, 1, 0x8000_0000]);

        switch.disable();
        assert_eq!(switch.mi(), [0x8000_0000; 4]);
        assert!(switch.set_mi(&[]).is_err());
        assert!(switch.set_mi(&[0; 5]).is_err());
    }
}
