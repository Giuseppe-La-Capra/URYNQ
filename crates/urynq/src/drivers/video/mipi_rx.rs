//! Driver for the MIPI CSI-2 receiver subsystem and its D-PHY, as in `pynq.lib.video.mipi_rx`.

use std::time::{Duration, Instant};

use crate::{Driver, Error, Ip, Mmio, Result};

const CORE_CONFIGURATION: usize = 0x00;
const PROTOCOL_CONFIGURATION: usize = 0x04;
const CORE_STATUS: usize = 0x10;
const DPHY_CONTROL: usize = 0x1000;
const DPHY_CL_STATUS: usize = 0x1018;
const DPHY_DL0_STATUS: usize = 0x101C;
const DPHY_DL1_STATUS: usize = 0x1020;

/// State of one lane of the D-PHY.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DphyLaneStatus {
    /// The lane has completed initialization.
    pub init_done: bool,
    /// The lane is in the stop state.
    pub stop_state: bool,
    /// Packets received on the lane. The clock lane does not count any.
    pub packet_count: u16,
}

/// State of the receiver and its D-PHY, to help find why a capture stalls.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MipiRxStatus {
    /// Long packets written to the line buffer.
    pub packet_count: u16,
    /// The stream line buffer is full.
    pub stream_line_buffer_full: bool,
    /// The short packet FIFO holds data.
    pub short_packet_fifo_not_empty: bool,
    /// The short packet FIFO is full.
    pub short_packet_fifo_full: bool,
    /// Number of data lanes in use.
    pub active_lanes: u32,
    /// Number of data lanes the receiver was built with.
    pub maximum_lanes: u32,
    /// The D-PHY is enabled.
    pub dphy_enabled: bool,
    /// The mode field of the clock lane.
    pub clock_lane_mode: u8,
    /// The clock lane.
    pub clock_lane: DphyLaneStatus,
    /// Data lanes 0 and 1.
    pub data_lanes: [DphyLaneStatus; 2],
}

/// Driver for the MIPI CSI-2 RX subsystem.
#[derive(Debug)]
pub struct MipiRx {
    regs: Mmio,
    _ip: Ip,
}

impl Driver for MipiRx {
    const BINDS: &'static [&'static str] = &["xilinx.com:ip:mipi_csi2_rx_subsystem:6.0"];

    fn new(ip: Ip) -> Result<Self> {
        Ok(Self { regs: ip.mmio_at(0)?, _ip: ip })
    }
}

impl MipiRx {
    /// Resets and enables the CSI-2 controller, then the D-PHY, in the order of PG232. It can be called
    /// again on a running receiver.
    ///
    /// `active_lanes` is the number of data lanes, and `timeout` how long the soft reset may take. PYNQ
    /// defaults to 2 lanes and one second.
    pub fn configure(&mut self, active_lanes: u32, timeout: Duration) -> Result<()> {
        let maximum = self.maximum_lanes()?;
        if !(1..=maximum).contains(&active_lanes) {
            return Err(Error::Unsupported(format!("active_lanes must be between 1 and {maximum}")));
        }
        if timeout.is_zero() {
            return Err(Error::Unsupported("the timeout must be greater than zero".into()));
        }

        self.regs.write(CORE_CONFIGURATION, 0x02)?;
        let deadline = Instant::now() + timeout;
        while self.regs.read(CORE_STATUS)? & 1 != 0 {
            if Instant::now() > deadline {
                return Err(Error::Peripheral(format!(
                    "MIPI CSI-2 RX soft reset did not complete within {timeout:?}"
                )));
            }
        }
        self.regs.write(CORE_CONFIGURATION, 0x00)?;
        let protocol = self.regs.read(PROTOCOL_CONFIGURATION)?;
        self.regs.write(PROTOCOL_CONFIGURATION, (protocol & !0x3) | (active_lanes - 1))?;
        self.regs.write(CORE_CONFIGURATION, 0x01)?;

        self.regs.write(DPHY_CONTROL, 0x01)?;
        self.regs.write(DPHY_CONTROL, 0x00)?;
        self.regs.write(DPHY_CONTROL, 0x02)
    }

    fn maximum_lanes(&self) -> Result<u32> {
        Ok(((self.regs.read(PROTOCOL_CONFIGURATION)? >> 3) & 0x3) + 1)
    }

    /// Reads the state of the controller and the D-PHY.
    pub fn status(&self) -> Result<MipiRxStatus> {
        let core = self.regs.read(CORE_STATUS)?;
        let clock = self.regs.read(DPHY_CL_STATUS)?;
        let data = |offset| -> Result<DphyLaneStatus> {
            let lane = self.regs.read(offset)?;
            Ok(DphyLaneStatus {
                init_done: lane & 1 << 3 != 0,
                stop_state: lane & 1 << 6 != 0,
                packet_count: (lane >> 16) as u16,
            })
        };
        Ok(MipiRxStatus {
            packet_count: (core >> 16) as u16,
            stream_line_buffer_full: core & 1 << 1 != 0,
            short_packet_fifo_not_empty: core & 1 << 2 != 0,
            short_packet_fifo_full: core & 1 << 3 != 0,
            active_lanes: (self.regs.read(PROTOCOL_CONFIGURATION)? & 0x3) + 1,
            maximum_lanes: self.maximum_lanes()?,
            dphy_enabled: self.regs.read(DPHY_CONTROL)? & 1 << 1 != 0,
            clock_lane_mode: (clock & 0x3) as u8,
            clock_lane: DphyLaneStatus {
                init_done: clock & 1 << 3 != 0,
                stop_state: clock & 1 << 4 != 0,
                packet_count: 0,
            },
            data_lanes: [data(DPHY_DL0_STATUS)?, data(DPHY_DL1_STATUS)?],
        })
    }
}
