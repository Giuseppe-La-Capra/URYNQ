//! Runtime overlays for AMD/Xilinx adaptive SoCs: a port of PYNQ to Rust, for programs that need to
//! react fast.
//!
//! [`Overlay::load`] loads a design and sets the clocks it needs, [`Overlay::attach`] uses one that is
//! already loaded, and [`Overlay::ip`] creates a [`Driver`] for an IP in it. `MIGRATING.md`, next to
//! this crate's `Cargo.toml`, puts PYNQ's API next to this one.
//!
//! The core, as PYNQ's `pynq` package:
//!
//! * [`overlay`]: loading designs, partial reconfiguration, and drivers for IP and hierarchies.
//! * [`hwh`]: the hardware handoff file (`.hwh`) that describes a design.
//! * [`bitstream`]: bitstream files (`.bit`).
//! * [`mmio`]: registers and memories.
//! * [`memory`]: buffers that hardware can read and write.
//! * [`interrupt`]: interrupts from the programmable logic.
//! * [`dma`]: the AXI DMA engine.
//! * [`gpio`]: PS GPIO pins.
//! * [`pmbus`]: the power, voltage, current and temperature sensors of the board.
//!
//! RFSoC support, as PYNQ's `xrfclk` and `xrfdc`:
//!
//! * [`rfclk`]: the LMK and LMX clock chips.
//! * `rfdc`: the RF data converters, with the `rfdc` feature.
//!
//! [`drivers`] has the rest of `pynq.lib`: AXI GPIO, IIC and stream switches, board LEDs, switches and
//! buttons, audio, CMAC, the debug bridge, WiFi, video, and the MicroBlaze subsystems with their Pmod
//! and Grove drivers.
//!
//! # Speed
//!
//! Names are resolved and bounds are checked once, when a [`Reg`] or [`Field`] is created. Using the
//! handle afterwards is a single load or store, which is what a tight control loop needs:
//!
//! ```
//! use urynq::Mmio;
//!
//! // On a board this would be a window onto an IP; here it is ordinary memory.
//! let regs = Mmio::anonymous(4096)?;
//! let control = regs.reg(0x00)?;
//! let busy = control.field(3, 1)?;
//!
//! for _ in 0..1000 {
//!     control.write(0b1000);
//!     assert_eq!(busy.read(), 1);
//! }
//! # Ok::<(), urynq::Error>(())
//! ```

#![doc(
    html_logo_url = "https://giuseppe-la-capra.github.io/URYNQ/images/mark.svg",
    html_favicon_url = "https://giuseppe-la-capra.github.io/URYNQ/favicon.svg"
)]
#![deny(unsafe_op_in_unsafe_fn)]
#![warn(missing_docs)]

pub mod bitstream;
mod clocks;
pub mod dma;
pub mod drivers;
mod error;
pub mod gpio;
pub mod hwh;
pub mod interrupt;
mod load;
pub mod memory;
pub mod mmio;
pub mod overlay;
pub mod pmbus;
pub mod rfclk;
#[cfg(feature = "rfdc")]
pub mod rfdc;
mod system;

pub use error::{Error, Result};
pub use hwh::Design;
pub use interrupt::Interrupt;
pub use memory::{Buffer, Memory};
pub use mmio::{Field, Mmio, Reg};
pub use overlay::{Driver, Hierarchy, Ip, Overlay};
