# Start a project

URYNQ is a library. A program for your system depends on it, as a Python script imports `pynq`.

## From the template

In a clone of URYNQ, run `templates/new-project.sh` with a name and, if you want, a directory:

```bash
git clone https://github.com/Giuseppe-La-Capra/URYNQ
cd URYNQ
templates/new-project.sh my-system ../my-system
```

The name is that of the program and of its Rust package. It starts with a letter and uses only
`a-z`, `0-9`, `-` and `_`. Without a directory, the script uses the name. It stops if the directory
exists.

The project has:

| File | Contents |
|---|---|
| `Cargo.toml` | the dependency on URYNQ |
| `.cargo/config.toml` | the `cargo board` and `cargo board32` commands |
| `src/main.rs` | loads the overlay and uses the IP |
| `src/my_ip.rs` | a driver for an IP of your own, with a test |
| `deploy.sh` | [builds, copies and runs on a board](build-and-deploy.md) |
| `README.md` | the commands of the project |

Check it:

```bash
cd ../my-system
cargo test
```

## In an existing Cargo project

1. Add URYNQ to `Cargo.toml`:

   ```toml
   [dependencies]
   urynq = { git = "https://github.com/Giuseppe-La-Capra/URYNQ", branch = "master" }
   ```

2. To build for a board, add this to `.cargo/config.toml`. If the file exists, add these tables to it:

   ```toml
   [alias]
   board = "build --release --target aarch64-unknown-linux-musl"
   board32 = "build --release --target armv7-unknown-linux-musleabihf"

   [target.aarch64-unknown-linux-musl]
   linker = "rust-lld"

   [target.armv7-unknown-linux-musleabihf]
   linker = "rust-lld"
   ```

3. Optional: URYNQ reports warnings through the [`log`](https://docs.rs/log) crate. Add a logger to see
   them, as the template does with `env_logger`:

   ```toml
   env_logger = { version = "0.11", default-features = false }
   ```

   ```rust
   fn main() {
       env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
   }
   ```

To deploy with a script, copy `deploy.sh` from `templates/urynq-app`.

## Choose a version of URYNQ

`branch = "master"` follows the latest URYNQ. `Cargo.lock` records the commit in use, and `cargo update`
fetches a newer one. To stay on one commit, use `rev` in place of `branch`:

```toml
urynq = { git = "https://github.com/Giuseppe-La-Capra/URYNQ", rev = "<commit>" }
```

## Turn on a feature

```toml
urynq = { git = "https://github.com/Giuseppe-La-Capra/URYNQ", branch = "master", features = ["rfdc"] }
```

The features are `rfdc` and `hdmi`. Both need [clang](install.md#clang-for-two-features).
