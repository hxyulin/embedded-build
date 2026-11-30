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
embedded-build project thumbv7em-none-eabihf path/to/board-a \
    thumbv7em-none-eabihf path/to/board-b > rust-project.json
```

`cargo` forwards the arguments after the subcommand, including any `--` separator.
`metadata` runs `cargo metadata --format-version=1` with the supplied options
and streams Cargo's JSON. Both use the caller's working directory and environment.
If `CARGO` is set, it selects the executable. Otherwise the tool looks up `cargo`
on `PATH`.

For boards that require different features of the same dependency, invoke Cargo
separately for each board. If the boards live in different workspaces, run each
command from its workspace directory so Cargo loads that directory's configuration.

`project` runs Cargo metadata and checks the normal library and binary targets for
each target/workspace pair. It emits one rust-analyzer project on stdout. Use
`host-tuple` for a native target. All workspaces must use the same Rust toolchain,
with `rust-src` installed. Configure the editor to load the generated
`rust-project.json` and rerun the command when build inputs change.

Each pair has its own crate graph, features and build-script outputs. This version
covers ordinary firmware and host builds. Test targets and save-time Cargo checks
need separate integration. The exporter uses Cargo metadata for dependency
edges and Cargo check messages for actual artifacts, features and build-script
outputs. Configurations that produce multiple library or build-script variants for
the same package and target within one Cargo check are rejected as ambiguous.

See the [two-board editor experiment](experiments/two-board-editor/README.md) for
a Cargo-derived rust-analyzer project spanning two independent workspaces.
