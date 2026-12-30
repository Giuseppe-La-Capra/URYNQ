# How URYNQ is built

URYNQ is one library crate, `crates/urynq`. It takes the role of PYNQ's `pynq` package, together with
`xrfclk` and `xrfdc`, but it is linked into your program instead of installed on the board. There is no
server, daemon or global registry in between: the program talks to the Linux kernel and to the hardware
itself.

## The layers

At the bottom is access to hardware. An `Mmio` is a window onto physical memory, and a `Reg` or `Field`
is a checked handle to one register or a group of its bits. A `Memory` hands out buffers that hardware
can reach. An `Interrupt` blocks until a signal of the design is high.

Above that is the description of the design. A `Design` is what the handoff file says: the modules, their
types, parameters, address ranges and registers, and how they are wired. It is only data. It can be read
and queried on any computer, and it never changes, except that partial reconfiguration makes a new one.

An `Overlay` joins the two: a design that is in the programmable logic. Drivers are created from it.

At the top are the drivers, in `dma`, `drivers` and `rfdc`, and your own. Code that has nothing to do
with the programmable logic, such as `gpio`, `pmbus` and `rfclk`, stands beside this and uses the kernel's
files directly.

## Overlay and its shared state

An `Overlay` is a reference-counted handle, so cloning it is cheap, and every driver keeps one alive.
Behind it are the design and a small amount of state that changes:

- which IP are in use;
- the address ranges that have been mapped, so that each is mapped once and every user of it sees the
  same window;
- for each partial region, the device tree overlay that was loaded for it;
- the interrupt controllers that have been set up.

The overlays that `pr_download` returns share this state with the overlay they come from. That is why an
IP that is in use through one is also in use through the other. Two separate calls of `load` or `attach`
do not share anything, which is one reason why their safety contract forbids other users of the logic.

## IP, drivers and hierarchies

An `Ip` is the exclusive right to use one module of the design. It gives the module's description and
maps its interfaces. Dropping it makes the module available again.

A driver is any type that implements `Driver`: it lists the types of IP it is for, and is built from an
`Ip`. Nothing is registered anywhere. The program names the type it wants, and `Overlay::ip` checks that
it fits the IP. This replaces the way PYNQ picks a class for each IP from `bindto` when the overlay is
created, and lets the compiler check what the program does with it.

A `Hierarchy` driver is the same idea for a block that contains several IP. It decides from the design
whether it fits, and usually creates drivers for the IP inside.

Because every module of the design is an IP, also those the processor cannot address, a driver can exist
for a stream FIFO or a clock generator, and can read its parameters.

## What loading does

`Overlay::load` follows the steps of PYNQ's `Overlay.download`, in `src/load.rs`:

1. It reads the bitstream, the handoff file next to it and, if present, the `.dtbo`. Errors in these files
   are found before the hardware is touched.
2. It reads from the design which family of chip it is for.
3. It sets all four PL clocks: those the design uses to the design's frequency, the others to 100 MHz.
4. It converts the bitstream to the form the kernel wants and writes it to `/lib/firmware`.
5. It uses the shutdown managers of the previous design, if URYNQ loaded it, to finish transfers and block
   new ones.
6. It records the shutdown managers of the new design in `/run/urynq-loaded`, for the next load, which
   may be by another process.
7. It tells the FPGA manager to load the file.
8. On Zynq UltraScale+, it sets the widths of the ports between processing system and logic as the design
   needs them, because they are otherwise those chosen at boot.
9. It gives the `.dtbo` to the kernel and checks that the kernel applied it.

`pr_download` is shorter. It removes the region's previous device tree overlay, loads the partial
bitstream, inserts the new overlay if there is one, and combines the design with that of the region. It
does not change clocks or port widths. `attach` only reads the handoff file.

## Simulation

`Overlay::simulated` gives an overlay whose registers are ordinary memory. `Memory::simulated` does the
same for buffers, with made-up physical addresses. Driver code then runs on any computer, and tests can
set what the hardware would report and check what the driver wrote. Nothing reacts to a write: a
simulation shows what a driver does, not what the hardware would do with it.

Inside the crate, loading is tested the same way: the files and registers it uses are taken from an
object that tests replace with a temporary folder and ordinary memory.

See [Test without hardware](../how-to/test-without-hardware.md).
