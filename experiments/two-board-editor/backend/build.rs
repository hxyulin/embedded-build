use std::{env, fs, path::PathBuf};

fn main() {
    let chip = if cfg!(feature = "chip-a") { "A" } else { "B" };
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo supplies OUT_DIR"));
    let source = format!(
        "pub const CHIP_{chip}_ID: &str = \"board-{chip}\";\n\
         pub const GENERATED_ID: &str = CHIP_{chip}_ID;\n"
    );
    fs::write(out_dir.join("chip.rs"), source).expect("write generated chip source");
}
