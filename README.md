# embedded-build

A small Cargo frontend for experimenting with embedded workspace tooling.

Install from this checkout:

```sh
cargo install --locked --path .
```

Run from the project directory:

```sh
embedded-build cargo check --target thumbv7em-none-eabihf -p board-a
embedded-build cargo test --target host-tuple
embedded-build metadata --locked
```

`cargo` forwards the arguments after the subcommand, including any `--` separator.
`metadata` runs `cargo metadata --format-version=1` with the supplied options
and streams Cargo's JSON. Both use the caller's working directory and environment.
If `CARGO` is set, it selects the executable. Otherwise the tool looks up `cargo`
on `PATH`.

For boards that require different features of the same dependency, invoke Cargo
separately for each board. If the boards live in different workspaces, run each
command from its workspace directory so Cargo loads that directory's configuration.

See the [two-board editor experiment](experiments/two-board-editor/README.md) for
a Cargo-derived rust-analyzer project spanning two independent workspaces.
