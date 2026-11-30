"""Export the two-board fixture using Cargo's resolved features and build outputs."""

import json
import os
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parent
TARGET = "thumbv7em-none-eabihf"
CARGO = os.environ.get("EMBEDDED_BUILD_CARGO", "cargo")
RUSTC = os.environ.get("RUSTC", "rustc")


def cargo_json(workspace, *args):
    return subprocess.check_output([CARGO, *args], cwd=workspace, text=True)


def load_board(workspace):
    metadata = json.loads(
        cargo_json(workspace, "metadata", "--format-version=1", "--locked",
                   "--filter-platform", TARGET)
    )
    artifacts = [
        json.loads(line)
        for line in cargo_json(
            workspace, "check", "--locked", "--target", TARGET, "--message-format=json"
        ).splitlines()
    ]
    scripts = {
        msg["package_id"]: msg for msg in artifacts if msg["reason"] == "build-script-executed"
    }
    for script in scripts.values():
        script["out_dir"] = str(Path(script["out_dir"]).resolve())
    return metadata, scripts


def main():
    boards = [load_board(ROOT / "boards" / name) for name in ("board-a", "board-b")]
    # The backend copies share a source file. Give both copies the same source roots,
    # including both generated directories, while retaining each copy's own OUT_DIR.
    backend_source = {
        "include_dirs": [
            str(ROOT / "backend" / "src"),
            *(msg["out_dir"] for _, scripts in boards for msg in scripts.values()),
        ],
        "exclude_dirs": [],
    }
    crates = []
    for metadata, scripts in boards:
        indices = {
            package["id"]: len(crates) + index
            for index, package in enumerate(metadata["packages"])
        }
        nodes = {node["id"]: node for node in metadata["resolve"]["nodes"]}
        for package in metadata["packages"]:
            package_id = package["id"]
            lib, = [target for target in package["targets"] if target["kind"] == ["lib"]]
            node = nodes[package_id]
            record = {
                "display_name": lib["name"],
                "edition": lib["edition"],
                "root_module": lib["src_path"],
                "target": TARGET,
                "is_workspace_member": True,
                "deps": [
                    {"crate": indices[dep["pkg"]], "name": dep["name"]} for dep in node["deps"]
                ],
                "cfg": [f"feature={json.dumps(feature)}" for feature in node["features"]],
            }
            if package_id in scripts:
                script = scripts[package_id]
                record["env"] = {**dict(script["env"]), "OUT_DIR": script["out_dir"]}
                record["cfg"].extend(script["cfgs"])
                record["source"] = backend_source
            crates.append(record)

    sysroot = subprocess.check_output([RUSTC, "--print", "sysroot"], text=True).strip()
    path = ROOT / "rust-project.json"
    sysroot_src = Path(sysroot) / "lib/rustlib/src/rust/library"
    if not sysroot_src.is_dir():
        raise SystemExit("Install rust-src for the active Rust toolchain")
    project = {"sysroot": sysroot, "sysroot_src": str(sysroot_src), "crates": crates}
    path.write_text(json.dumps(project, indent=2) + "\n")
    print(path)


if __name__ == "__main__":
    main()
