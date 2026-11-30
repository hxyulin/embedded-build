# Two board configurations in one editor session

Two independent Cargo workspaces depend on the same backend source. Each enables a different
chip feature and Cargo gives each build script its own `OUT_DIR`. The build script generates
a chip-specific constant. The exporter reads Cargo metadata and build messages for each
workspace and emits both graphs in a single `rust-project.json`.

Use Python 3 and one Rust toolchain with rust-analyzer, Rust sources, and the ARM target:

```sh
rustup component add rust-src rust-analyzer
rustup target add thumbv7em-none-eabihf
python3 generate.py
python3 probe.py
```

The probe opens both board roots in one rust-analyzer LSP session. It checks that go-to-definition
for each chip constant lands in that board's generated file. It then opens the shared backend
source directly and reports which generated definition rust-analyzer chooses.

With rust-analyzer 1.100.0, both board lookups passed. The shared file used chip A when
the chip A graph came first and chip B when the graph order was reversed. Board-root
navigation still resolved to the correct generated files in both orders.

The exporter is specific to this fixture. It models library targets with one instance of each
package per workspace. It does not route save-time checks or cover host tests, hardware tests,
or proc macros. Run the generator again after changing the build inputs.
