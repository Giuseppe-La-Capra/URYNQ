#!/bin/sh
# Builds for the board, copies the program and the overlay to it, and runs it there.
#
#   ./deploy.sh xilinx@192.168.2.99 path/to/design.bit
#
# The .hwh (and .dtbo, if there is one) next to the bitstream are copied too. Set TARGET to
# armv7-unknown-linux-musleabihf for a Zynq-7000 board. Loading an overlay needs root on the board,
# as with PYNQ, so the program runs with sudo.
set -eu

[ $# -ge 2 ] || { echo "usage: $0 USER@BOARD DESIGN.bit [ARGS...]" >&2; exit 1; }
board=$1
bit=$2
shift 2
target=${TARGET:-aarch64-unknown-linux-musl}
app=$(sed -n 's/^name *= *"\(.*\)"/\1/p' Cargo.toml | head -n 1)
dir=${REMOTE_DIR:-$app}

cargo build --release --target "$target"
files="target/$target/release/$app $bit ${bit%.bit}.hwh"
[ -f "${bit%.bit}.dtbo" ] && files="$files ${bit%.bit}.dtbo"

ssh "$board" "mkdir -p '$dir'"
# shellcheck disable=SC2086
scp $files "$board:$dir/"
ssh -t "$board" "cd '$dir' && sudo ./$app $(basename "$bit") $*"
