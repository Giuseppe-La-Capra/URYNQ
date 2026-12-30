# Glossary

| Term | Meaning |
|---|---|
| Address range, segment | A range of physical addresses at which the processor reaches an interface of an IP. In URYNQ, a `Segment`. |
| AXI | The bus standard that connects the processor, memory and IP. AXI4-Stream is the form without addresses, for streams of data. |
| Bitstream | The configuration of the programmable logic, in a `.bit` file. A partial bitstream configures one region only. |
| Device tree overlay (`.dtbo`) | A description of hardware that is added to the running Linux kernel, so that its drivers find what a design provides. |
| DMA | Direct memory access: hardware moves data to or from memory itself. |
| EMIO | GPIO lines and other signals of the processing system that are routed into the programmable logic. |
| FPGA manager | The Linux interface that loads bitstreams, at `/sys/class/fpga_manager`. |
| Handoff file (`.hwh`) | The XML file that Vivado writes to describe a block design: IP, addresses, registers, connections and clocks. |
| Hierarchy | A block of the design that contains other IP, such as `video/hdmi_in`. |
| IOP | I/O processor: a MicroBlaze subsystem that drives a Pmod or other connector. |
| IP | A block in the design, from a vendor or your own. |
| MicroBlaze | AMD's soft processor, built from programmable logic. |
| MMIO | Memory-mapped input and output: registers that are read and written as memory addresses. In URYNQ, `Mmio`. |
| MTS | Multi-tile synchronization of the RF data converters. |
| Overlay | A design for the programmable logic that software loads and uses, with its handoff file. In URYNQ, `Overlay`. |
| Partial region | A part of the programmable logic that can be reconfigured while the rest keeps running. Loading into it is partial reconfiguration, or DFX. |
| PL | Programmable logic: the FPGA part of the chip. |
| PL clock | One of the four clocks, 0 to 3, from the processing system to the programmable logic. |
| Pmod, Grove | Connector standards for small peripheral modules. |
| PS | Processing system: the Arm processors and their peripherals. |
| PYNQ | AMD's Python framework for these chips, of which URYNQ is a port. |
| RFSoC | A Zynq UltraScale+ chip with RF data converters. |
| Shutdown manager | An IP that finishes the transfers on an AXI connection and blocks new ones before the logic behind it is replaced. |
| TICS file | A register file exported by TI's TICS Pro for a clock chip, one value per line. |
| UIO | Userspace I/O: Linux devices through which a program waits for interrupts. |
| VDMA | Video DMA: moves video frames between memory and a stream. |
| VLNV | Vendor, library, name and version: the type of an IP, such as `xilinx.com:ip:axi_dma:7.1`. |
| XRT | Xilinx Runtime, a library that PYNQ uses for buffers. URYNQ does not need it. |
| XVC | Xilinx Virtual Cable: a protocol for JTAG over a network. |
| `zocl` | The kernel driver of XRT, which URYNQ uses directly to allocate buffers. |
| Zynq-7000, Zynq UltraScale+ | The two families of chips that URYNQ supports. |
