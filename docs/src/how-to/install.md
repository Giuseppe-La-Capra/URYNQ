# Install the tools

You build programs on your computer. The board needs no Rust.

## Rust

1. Install Rust from <https://rustup.rs>. URYNQ needs Rust 1.82 or newer. To update an older
   installation:

   ```bash
   rustup update
   ```

2. Add the board targets:

   ```bash
   rustup target add aarch64-unknown-linux-musl armv7-unknown-linux-musleabihf
   ```

| Target | Boards |
|---|---|
| `aarch64-unknown-linux-musl` | Zynq UltraScale+, RFSoC included |
| `armv7-unknown-linux-musleabihf` | Zynq-7000 |

No cross compiler is needed: the project template links with `rust-lld`, which comes with Rust.

## clang, for two features

Only the `rfdc` and `hdmi` features need clang, to build AMD's C drivers. Install it with the package
manager of your system, for example on Debian or Ubuntu:

```bash
sudo apt install clang
```

The build runs `clang`. To use another one, set `URYNQ_CLANG` to its name or path:

```bash
URYNQ_CLANG=clang-18 cargo board
```

See [Cargo features and targets](../reference/features.md).

## Other tools

- `git`, to clone URYNQ for its project template.
- `ssh` and `scp`, which the template's `deploy.sh` uses to reach the board.

## Next

[Start a project](new-project.md).
