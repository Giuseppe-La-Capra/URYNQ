# urynq-app

A program that uses [URYNQ](https://github.com/Giuseppe-La-Capra/URYNQ), PYNQ in Rust, to load an
overlay and drive its IP.

With PYNQ, you install a Python package on the board and write scripts there. With URYNQ, you write the
program on your computer, build it into one file for the board, and copy that file over. The board needs
no Rust, no Python and no libraries.

## Once, on your computer

Install Rust from <https://rustup.rs>, then the board targets:

```bash
rustup target add aarch64-unknown-linux-musl armv7-unknown-linux-musleabihf
```

Nothing else is needed: Rust links the board programs itself. Only the `rfdc` and `hdmi` features of
URYNQ need clang as well.

## Day to day

| What | Command |
|---|---|
| Run the tests, on your computer, with simulated registers | `cargo test` |
| Run the program on your computer, with simulated registers | `cargo run -- --simulate design.hwh` |
| Build for Zynq UltraScale+ and RFSoC | `cargo board` |
| Build for Zynq-7000 | `cargo board32` |
| Build, copy to the board with the overlay, and run there | `./deploy.sh xilinx@BOARD design.bit` |

The board program is `target/aarch64-unknown-linux-musl/release/urynq-app`
(or `armv7-unknown-linux-musleabihf` for `board32`). It needs the `.hwh` next to the `.bit`, as PYNQ
does, and root to load the overlay. `deploy.sh` copies both and runs the program with sudo; set
`TARGET=armv7-unknown-linux-musleabihf` for a Zynq-7000 board.

## The parts

- `src/main.rs`: loads the overlay (`Overlay::load`, PYNQ's `Overlay("design.bit")`) and uses the IP.
- `src/my_ip.rs`: a driver for an IP of your own, PYNQ's `DefaultIP` subclass with `bindto`, and a
  test of it without hardware. Copy it for each IP that needs one.
- `Cargo.toml`: where URYNQ comes from, and which of its optional features you use.
- `.cargo/config.toml`: the `cargo board` commands.

URYNQ's `MIGRATING.md` shows the PYNQ way and the URYNQ way side by side, for every part of PYNQ.

## Which URYNQ

`Cargo.toml` takes URYNQ from its `master` branch. `cargo update` fetches the latest; `Cargo.lock`
records the one in use. To stay on one version, replace `branch = "master"` by `rev = "..."` with a
commit of URYNQ.

## The board

Any Linux image for the board that PYNQ runs on works, such as a PYNQ SD card image. URYNQ uses the
same parts of the kernel as PYNQ: the FPGA manager to load bitstreams, configfs to load device tree
overlays, UIO for interrupts, and the `zocl` driver for DMA buffers.
