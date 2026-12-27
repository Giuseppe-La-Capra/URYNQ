//! Runtime overlays for AMD/Xilinx adaptive SoCs.
//!
//! This is a Rust counterpart to PYNQ, for programs that need to react fast. It is made of:
//!
//! * [`overlay`]: loading a design into the programmable logic, and drivers for the IP in it.
//! * [`bitstream`]: reading bitstream files (`.bit`).
//! * [`rfclk`]: the clock chips of RFSoC boards.
//! * `rfdc`: the RF data converters of RFSoCs, with the `rfdc` feature.
//! * [`dma`]: the driver for the AXI DMA engine.
//! * [`gpio`]: PS GPIO pins through the Linux sysfs interface.
//! * [`memory`]: buffers that hardware can read and write.
//! * [`mmio`]: reading and writing registers and memories.
//! * [`pmbus`]: power, voltage, current and temperature sensors of the board.
//! * [`interrupt`]: waiting for interrupts from the programmable logic.
//! * [`hwh`]: reading the hardware handoff file (`.hwh`) that describes a design.
//! * [`drivers`]: drivers for other IP, such as GPIO, I2C and stream switches.
//!
//! [`Overlay::load`] loads a design and sets the clocks it needs. [`Overlay::attach`] uses one that is
//! already loaded.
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
