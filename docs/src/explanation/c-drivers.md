# The C drivers

Most of URYNQ is Rust. Two parts are not: the RF data converters (feature `rfdc`) and the Xilinx HDMI 2.0
subsystem (feature `hdmi`) are driven by AMD's C drivers.

## Why C

PYNQ does the same. Its `xrfdc` package wraps AMD's RFdc driver, and its HDMI 2.0 support wraps AMD's
drivers through PYNQ's `hdmi_functions.c`. These drivers are large and encode how the hardware has to be
handled: sequences, calibration, clocking. Rewriting them would be a large amount of code that could only
be trusted after long testing on hardware, and it would have to follow every change by AMD. Keeping them
unchanged means the hardware is treated as under PYNQ, and they can be updated by replacing files.

## What is included

- `rfdc/src`: the RFdc driver from AMD's embeddedsw repository, tag `xilinx_v2025.2`, unchanged.
- `hdmi/src`: the HDMI, video timing and video PHY drivers from embeddedsw at the commit that PYNQ pins,
  unchanged.
- `hdmi/pynq/hdmi_functions.c`: PYNQ 4.1.0's file, unchanged.

Around them, URYNQ adds a `glue.c` for each, for what the drivers expect from their surroundings: logging,
assertions, creating and freeing instances and, for HDMI, the configuration tables that PYNQ generates.
Messages of the drivers go to the `log` crate. The Rust structures of the RF driver are generated from its
headers.

## How they are built

The build script `build.rs` compiles them with clang, only when their feature is on. Clang can produce code
for any target, so building for a board needs no cross compiler.

The usual difficulty is headers: C code includes files of the C library of the target, which a computer
without a cross toolchain does not have. The build uses `-nostdinc` to ignore the headers of the building
computer and provides its own small ones in `rfdc/include` and `hdmi/include`, which declare only what the
drivers use. Together with the headers that are part of clang itself, that is enough to compile. The
functions they declare, such as memory allocation and formatting, come from the C library that Rust links
into the program anyway.

Set `URYNQ_CLANG` to use another program than `clang`.

## Checking that both sides agree

Rust and C must agree on the layout of the data they share; if they did not, memory would be corrupted
without a sign. Each glue file exports sizes as the C compiler sees them. The RF driver compares the size
of every mirrored structure with that of its Rust counterpart when a driver is created. The HDMI driver
checks that C addresses have the size of a Rust `usize`. A mismatch is an error instead of a fault later.
The check is on sizes, not on the order of fields.

## Limits that come with them

The RF driver is not thread-safe, so calls on one converter take turns. The HDMI drivers keep global
state, so all HDMI calls take turns. PYNQ's HDMI library is built for one hardware configuration, that of
the ZCU104 base overlay (GTHE4 transceivers, two pixels per clock, 8 bits per component, no HDCP), whatever
the design says, and so is URYNQ's. Interrupts are not used: the handlers run while the driver polls.

Neither has been run on a board with URYNQ.

## Licences

URYNQ is under the BSD 3-Clause licence, as PYNQ. AMD's drivers in `rfdc/src` and `hdmi/src` are under the
MIT licence, and `hdmi_functions.c` under BSD 3-Clause. The `LICENSE` files in `rfdc` and `hdmi` give the
details. A program built with these features contains the MIT-licensed code, so its notice goes with the
program.
