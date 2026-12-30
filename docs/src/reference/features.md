# Cargo features and targets

## Features

No feature is on by default.

| Feature | Adds | Needs |
|---|---|---|
| `rfdc` | The `urynq::rfdc` module: the RF data converters of RFSoCs, through AMD's C driver | clang |
| `hdmi` | `Vphy`, `HdmiRxSs` and `HdmiTxSs` in `urynq::drivers::video`: the Xilinx HDMI 2.0 subsystem of Zynq UltraScale+, through AMD's C drivers | clang |

```toml
urynq = { git = "https://github.com/Giuseppe-La-Capra/URYNQ", branch = "master", features = ["rfdc"] }
```

The build script runs `clang`. Set the environment variable `URYNQ_CLANG` to use another program. No C
library or headers of the target are needed; see [The C drivers](../explanation/c-drivers.md).

The HDMI drivers are built for one hardware configuration, that of the ZCU104 base overlay.

## Targets

| Target | Boards |
|---|---|
| `aarch64-unknown-linux-musl` | Zynq UltraScale+, including RFSoC |
| `armv7-unknown-linux-musleabihf` | Zynq-7000 |

```bash
rustup target add aarch64-unknown-linux-musl armv7-unknown-linux-musleabihf
```

The crate is for Linux. Its tests run on your computer, against simulated registers and files. Versal is
not supported.

## Linker

To build for a board without a cross compiler, the project that you build sets Rust's own linker, in its
`.cargo/config.toml`:

```toml
[target.aarch64-unknown-linux-musl]
linker = "rust-lld"

[target.armv7-unknown-linux-musleabihf]
linker = "rust-lld"
```

Cargo does not take this from a dependency, so your own project needs the file. The project template has
it, with the aliases `cargo board` (64-bit) and `cargo board32` (32-bit). The result is a static binary.

## Rust version

The minimum supported Rust version (`rust-version` in `Cargo.toml`) is 1.82. The crate uses the 2021
edition.

## Dependencies

| Crate | Version | Used for |
|---|---|---|
| `libc` | 0.2 | System calls: `mmap`, `ioctl`, `poll` |
| `log` | 0.4 | Warnings and messages |
| `roxmltree` | 0.20 | Reading handoff files |
| `cc` | 1 | Building the C drivers; only with `rfdc` or `hdmi` |

The tests also use `serde_json` 1.

To see the messages that URYNQ logs, your program needs a logger, such as `env_logger`, which the project
template uses.
