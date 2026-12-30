#!/usr/bin/env bash
# Builds for the board, copies the program and the overlay to it, and runs it there.
#
#   ./deploy.sh xilinx@192.168.2.99 path/to/design.bit [ARGS...]
#
# The .hwh (and .dtbo, if there is one) next to the bitstream are copied too. ARGS go to the program,
# after the bitstream. Set TARGET to armv7-unknown-linux-musleabihf for a Zynq-7000 board, and
# REMOTE_DIR for the folder on the board (default: the program's name, in the home folder). Loading an
# overlay needs root on the board, as with PYNQ, so the program runs with sudo.
set -euo pipefail

if [ $# -lt 2 ]; then
    echo "usage: $0 USER@BOARD DESIGN.bit [ARGS...]" >&2
    exit 1
fi
board=$1
bit=$2
shift 2
target=${TARGET:-aarch64-unknown-linux-musl}
app=$(sed -n 's/^name *= *"\(.*\)"/\1/p' Cargo.toml | head -n 1)
dir=${REMOTE_DIR:-$app}

cargo build --release --target "$target"
files=("target/$target/release/$app" "$bit" "${bit%.bit}.hwh")
if [ -f "${bit%.bit}.dtbo" ]; then
    files+=("${bit%.bit}.dtbo")
fi

# The remote shell reads the command line again, so everything in it is quoted for that shell.
printf -v remote_dir '%q' "$dir"
printf -v command 'cd %q && sudo ./%q %q' "$dir" "$app" "$(basename "$bit")"
for arg in "$@"; do
    printf -v command '%s %q' "$command" "$arg"
done

ssh "$board" "mkdir -p $remote_dir"
scp "${files[@]}" "$board:$remote_dir/"
ssh -t "$board" "$command"
