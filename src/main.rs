mod project;

use std::env;
use std::process::{self, Command};

const USAGE: &str = "\
Usage:
  embedded-build cargo <args>...
  embedded-build metadata [args]...
  embedded-build project <target> <workspace> [<target> <workspace>]...

Commands:
  cargo      Forward arguments directly to Cargo
  metadata   Emit Cargo metadata in JSON format version 1
  project    Emit a rust-analyzer project from independent Cargo checks
";

fn main() {
    let mut args = env::args_os().skip(1);
    let command = args.next();
    let mut cargo = Command::new(env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));

    match command.as_deref().and_then(|arg| arg.to_str()) {
        Some("project") => {
            if let Err(error) = project::export(cargo.get_program(), args.collect()) {
                eprintln!("embedded-build: {error}");
                process::exit(1);
            }
            return;
        }
        Some("cargo") => {}
        Some("metadata") => {
            cargo.args(["metadata", "--format-version=1"]);
        }
        None if command.is_none() => {
            print!("{USAGE}");
            return;
        }
        Some("-h" | "--help") => {
            print!("{USAGE}");
            return;
        }
        _ => {
            eprintln!("{USAGE}");
            process::exit(2);
        }
    }

    match cargo.args(args).status() {
        Ok(status) => process::exit(status.code().unwrap_or(1)),
        Err(error) => {
            eprintln!(
                "embedded-build: could not start {:?}: {error}",
                cargo.get_program()
            );
            process::exit(1);
        }
    }
}
