#!/bin/sh
# Creates a project that uses URYNQ, from the template next to this script.
#
#   templates/new-project.sh my-system [../my-system]
#
# The name is the name of the program and of its Rust package: lowercase letters, digits, - and _.
set -eu

[ $# -ge 1 ] || { echo "usage: $0 NAME [DIRECTORY]" >&2; exit 1; }
name=$1
dir=${2:-$name}
case $name in
    *[!a-z0-9_-]* | [!a-z]*) echo "the name must start with a letter and use only a-z, 0-9, - and _" >&2; exit 1 ;;
esac
[ ! -e "$dir" ] || { echo "$dir exists already" >&2; exit 1; }

template=$(dirname "$0")/urynq-app
mkdir -p "$dir"
cp -R "$template/." "$dir/"
rm -rf "$dir/target" "$dir/Cargo.lock"
for file in Cargo.toml src/main.rs README.md; do
    sed "s/urynq-app/$name/g" "$dir/$file" > "$dir/$file.new" && mv "$dir/$file.new" "$dir/$file"
done
echo "Created $dir. Next: cd $dir && cargo test"
