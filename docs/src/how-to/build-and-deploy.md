# Build and deploy to a board

These steps are for a project made [from the template](new-project.md). Nothing has been run on a
board yet.

## Build

For Zynq UltraScale+ and RFSoC:

```bash
cargo board
```

For Zynq-7000:

```bash
cargo board32
```

The commands are aliases, defined in `.cargo/config.toml`, for a release build of a target. The result
is one static program:

- `target/aarch64-unknown-linux-musl/release/NAME`
- `target/armv7-unknown-linux-musleabihf/release/NAME`

`NAME` is the name of your package.

## Build with features

The features are part of the dependency in `Cargo.toml`, not of the build command:

```toml
urynq = { git = "https://github.com/Giuseppe-La-Capra/URYNQ", branch = "master", features = ["rfdc"] }
```

`rfdc` is for the RF data converters, `hdmi` for the Xilinx HDMI 2.0 subsystem. Both need
[clang](install.md#clang-for-two-features).

## Deploy with `deploy.sh`

Run the script from the project folder:

```bash
./deploy.sh xilinx@BOARD path/to/design.bit
```

It does this:

1. Builds the program.
2. Creates the folder on the board.
3. Copies the program, `design.bit`, `design.hwh` and, if there is one, `design.dtbo`.
4. Runs the program on the board with `sudo`, with `design.bit` as its first argument.

Arguments after the bitstream go to your program:

```bash
./deploy.sh xilinx@BOARD path/to/design.bit --verbose
```

Do not use spaces in the path of the bitstream; the script does not handle them.

Two environment variables change what the script does:

| Variable | Meaning | Default |
|---|---|---|
| `TARGET` | the Rust target to build | `aarch64-unknown-linux-musl` |
| `REMOTE_DIR` | the folder on the board | the package name, in the home folder of the user |

For a Zynq-7000 board:

```bash
TARGET=armv7-unknown-linux-musleabihf ./deploy.sh xilinx@BOARD path/to/design.bit
```

To use another folder:

```bash
REMOTE_DIR=/home/xilinx/test ./deploy.sh xilinx@BOARD path/to/design.bit
```

## Copy by hand

1. Build the program.
2. Copy it and the design, for a program called `my-system`:

   ```bash
   scp target/aarch64-unknown-linux-musl/release/my-system design.bit design.hwh xilinx@BOARD:
   ```

   Add `design.dtbo` if the design has one. The three files of a design have the same name.

3. On the board, run the program as root:

   ```bash
   sudo ./my-system design.bit
   ```

See [Prepare a board](prepare-board.md) for what the board needs.
