# Two board configurations in one editor session

Two independent Cargo workspaces depend on the same backend source. Each enables a different
chip feature and Cargo gives each build script its own `OUT_DIR`. The build script generates
a chip-specific constant. The exporter reads Cargo metadata and build messages for each
workspace and emits both graphs in a single `rust-project.json`.

Use Python 3 and one Rust toolchain with rust-analyzer, Rust sources, and the ARM target:

```sh
rustup component add rust-src rust-analyzer
rustup target add thumbv7em-none-eabihf
cargo install --locked --path ../..
embedded-build project thumbv7em-none-eabihf boards/board-a \
    thumbv7em-none-eabihf boards/board-b > rust-project.json
python3 probe.py
```

The probe opens both board roots in one rust-analyzer LSP session. It checks that go-to-definition
for each chip constant lands in that board's generated file. It then opens the shared backend
source directly and reports which generated definition rust-analyzer chooses.

With rust-analyzer 1.100.0, both board lookups passed. The shared file used chip A when
the chip A graph came first and chip B when the graph order was reversed. Board-root
navigation still resolved to the correct generated files in both orders.

The probe covers board-root navigation and the context selected in shared code.
Save-time diagnostics, host tests and hardware tests are outside this probe.
