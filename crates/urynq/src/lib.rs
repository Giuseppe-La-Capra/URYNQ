//! Runtime overlays for AMD/Xilinx adaptive SoCs.
//!
//! This is the start of a Rust counterpart to PYNQ. It currently covers two things:
//!
//! * [`hwh`]: reading the hardware handoff file (`.hwh`) that describes a design.
//! * [`mmio`]: reading and writing the design's registers and memories.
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

mod error;
pub mod hwh;
pub mod mmio;

pub use error::{Error, Result};
pub use hwh::Design;
pub use mmio::{Field, Mmio, Reg};
