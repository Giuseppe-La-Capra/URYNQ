# Your first program

In this lesson you make a program that reads the description of an FPGA design and lists the IP in it.
You run it on your computer, with simulated registers, and then build it for a board.

You need a Linux computer with `git`. You need a board only for the last step.

## 1. Install the tools

Install Rust from <https://rustup.rs>. Then add the two board targets:

```bash
rustup target add aarch64-unknown-linux-musl armv7-unknown-linux-musleabihf
```

## 2. Make a project

Clone URYNQ, and create a project from its template:

```bash
git clone https://github.com/Giuseppe-La-Capra/URYNQ
cd URYNQ
templates/new-project.sh my-system ../my-system
cd ../my-system
```

The script prints:

```text
Created ../my-system. Next: cd ../my-system && cargo test
```

## 3. Run the test

```bash
cargo test
```

The first run downloads URYNQ and its dependencies. It ends like this:

```text
running 1 test
test my_ip::tests::starts ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

## 4. Run the program without a board

A design is described by a handoff file (`.hwh`) that Vivado writes. The clone has one for testing.
Run the program on it:

```bash
cargo run -- --simulate ../URYNQ/crates/urynq/tests/data/resizer.hwh
```

After the build messages, the program lists the IP that the processor can address:

```text
axi_dma_0 (xilinx.com:ip:axi_dma:7.1)
resize_accel_0 (xilinx.com:hls:resize_accel:1.0)
```

Each line has the path of an IP in the block design, and its type.

## 5. Build for the board

For a Zynq UltraScale+ or RFSoC board:

```bash
cargo board
```

The program is `target/aarch64-unknown-linux-musl/release/my-system`. It is one static file.

For a Zynq-7000 board, use `cargo board32`. The program is then in
`target/armv7-unknown-linux-musleabihf/release`.

## 6. Run it on a board

URYNQ has not been run on a board yet, so this step is how it is meant to work, not a recorded run.

You need a design of your own: `design.bit` and `design.hwh`, in the same folder and with the same
name. The board needs a Linux image as described in [Prepare a board](../how-to/prepare-board.md).
Put the address of your board in place of `BOARD`:

```bash
./deploy.sh xilinx@BOARD path/to/design.bit
```

For a Zynq-7000 board:

```bash
TARGET=armv7-unknown-linux-musleabihf ./deploy.sh xilinx@BOARD path/to/design.bit
```

The script builds the program, copies it and the design to the board, and runs it there with `sudo`.
The expected output is the list of the IP in your design, as in step 4.

## Next

- [Your first driver](first-driver.md): control an IP of your own.
- [Start a project](../how-to/new-project.md), also inside an existing Cargo project.
- [Build and deploy to a board](../how-to/build-and-deploy.md): the other options.
