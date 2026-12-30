# Contributing

URYNQ is a port of PYNQ 4.1.0 (PYNQ commit
[`d2b03f2`](https://github.com/Xilinx/PYNQ/tree/d2b03f2f6e877a4eac80e84f094df9a73c537499)). A change
should keep it doing what PYNQ does, unless the difference is intended and written down in
[Differences from PYNQ](reference/differences.md).

## The code

The library is `crates/urynq`. Before sending a change, run in that folder:

```bash
cargo fmt
cargo clippy --all-targets -- -D warnings
cargo test
cargo test --features rfdc,hdmi   # needs clang
```

Everything is tested against simulated registers and files; see
[Test without hardware](how-to/test-without-hardware.md). A driver comes with a test that runs it on
an `Overlay::simulated` design.

The API documentation follows the [Rust API Guidelines](https://rust-lang.github.io/api-guidelines/documentation.html):
every public item has a doc comment, whose first sentence says what it is or does, and functions say
when they fail. Unsafe functions have a `# Safety` section that says what the caller must ensure.
Examples use `?`, not `unwrap`. Check the documentation with:

```bash
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --features rfdc,hdmi
```

## The documentation

This site is made with [mdBook](https://rust-lang.github.io/mdBook/) from the `docs` folder. It follows
the [Diátaxis](https://diataxis.fr/) framework, which sorts documentation by what the reader needs:

| Part | For | Written as |
|---|---|---|
| Tutorials | learning, by doing something that works from start to end | a lesson: do this, then this; little explanation |
| How-to guides | a task the reader already has | steps towards the goal, for someone who knows the basics |
| Reference | looking things up | complete and dry: what there is, not how to use it |
| Explanation | understanding | the why: background, design and trade-offs |

A page is one of the four; if it starts to be two, it is split, and the pages link to each other.

### Style

- Plain English, short sentences, active voice. Say what something does, not that it is easy, simple,
  powerful or seamless.
- Address the reader as "you". Name things by the names in the code.
- Show commands in fenced blocks tagged `bash`, one command per line, with no prompt sign. Show code in
  blocks tagged `rust`; mark them `rust,ignore` when they are a fragment that does not compile alone.
- Only document what the code does. Every function, type and feature named on a page exists; check it in
  the source before writing it down.
- Link to the API documentation for details instead of repeating them, as
  `[Overlay::load](../api/urynq/overlay/struct.Overlay.html#method.load)` from a page in a section folder.
- Say what has not been tried on a board where it matters.

### Building and publishing

```bash
cd docs
mdbook serve --open      # the guide, rebuilt on every change
./publish.sh --build     # the guide and the API documentation, into docs/book
```

The site is published by itself: the workflow `.github/workflows/docs.yml` runs `publish.sh` on every
change to `master` that affects the site (the `docs` folder, the crate's source, `MIGRATING.md`, its
`Cargo.toml` or the licence). It can also be run by hand from the repository's **Actions** tab, and
`./publish.sh` without `--build` publishes from your computer.

`mdbook` is a single program: download it from the
[mdBook releases](https://github.com/rust-lang/mdBook/releases), or run `cargo install mdbook`.
`publish.sh` builds the guide, builds the API documentation into its `api` folder, and pushes the result
to the `gh-pages` branch, which GitHub Pages serves. The branch holds one commit, replaced each time.

GitHub Pages is turned on once, in the repository's settings: **Settings → Pages → Build and deployment**,
source **Deploy from a branch**, branch **gh-pages**, folder **/ (root)**. The site is then at
<https://giuseppe-la-capra.github.io/URYNQ/>, a minute or so after each publish.
