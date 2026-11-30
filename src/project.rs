use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::error::Error;
use std::ffi::{OsStr, OsString};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use cargo_metadata::{Artifact, BuildScript, DependencyKind, Message, Metadata, PackageId};
use serde::Serialize;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Serialize)]
struct Project {
    sysroot: PathBuf,
    sysroot_src: PathBuf,
    crates: Vec<Crate>,
}

#[derive(Serialize)]
struct Crate {
    display_name: String,
    root_module: PathBuf,
    edition: String,
    target: String,
    is_workspace_member: bool,
    deps: Vec<Dependency>,
    cfg: Vec<String>,
    env: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    proc_macro_dylib_path: Option<PathBuf>,
    is_proc_macro: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    source: Option<Source>,
}

#[derive(Serialize)]
struct Dependency {
    #[serde(rename = "crate")]
    index: usize,
    name: String,
}

#[derive(Clone, Serialize)]
struct Source {
    include_dirs: BTreeSet<PathBuf>,
    exclude_dirs: Vec<PathBuf>,
}

pub(crate) fn export(cargo: &OsStr, args: Vec<OsString>) -> Result<()> {
    if args.is_empty() || args.len() % 2 != 0 {
        return Err("project expects one or more <target> <workspace> pairs".into());
    }

    let rustc = env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let mut sysroot = None;
    let mut crates = Vec::new();
    for pair in args.chunks_exact(2) {
        let target = pair[0].to_str().ok_or("target must be UTF-8")?;
        let workspace = Path::new(&pair[1]).canonicalize()?;
        let result = (|| -> Result<()> {
            let root = PathBuf::from(run(&rustc, &workspace, &["--print", "sysroot"])?.trim());
            if sysroot.as_ref().is_some_and(|previous| previous != &root) {
                return Err("all workspaces must use the same Rust sysroot".into());
            }
            sysroot = Some(root);
            add_workspace(cargo, &rustc, &workspace, target, &mut crates)
        })();
        result.map_err(|error| format!("{} ({target}): {error}", workspace.display()))?;
    }
    add_source_roots(&mut crates);
    let sysroot = sysroot.ok_or("missing Rust sysroot")?;
    let sysroot_src = sysroot.join("lib/rustlib/src/rust/library");
    if !sysroot_src.is_dir() {
        return Err(format!(
            "Rust sources are missing at {}. Install rust-src.",
            sysroot_src.display()
        )
        .into());
    }

    let mut stdout = io::stdout().lock();
    serde_json::to_writer_pretty(
        &mut stdout,
        &Project {
            sysroot,
            sysroot_src,
            crates,
        },
    )?;
    writeln!(stdout)?;
    Ok(())
}

fn run(program: &OsStr, workspace: &Path, args: &[&str]) -> Result<String> {
    let output = Command::new(program)
        .current_dir(workspace)
        .args(args)
        .stderr(std::process::Stdio::inherit())
        .output()?;
    let stdout = String::from_utf8(output.stdout)?;
    if !output.status.success() {
        for message in Message::parse_stream(stdout.as_bytes()).flatten() {
            if let Message::CompilerMessage(message) = message {
                if let Some(rendered) = message.message.rendered {
                    eprint!("{rendered}");
                }
            }
        }
        return Err(format!(
            "{program:?} {} exited with {}",
            args.join(" "),
            output.status
        )
        .into());
    }
    Ok(stdout)
}

fn add_workspace(
    cargo: &OsStr,
    rustc: &OsStr,
    workspace: &Path,
    target: &str,
    crates: &mut Vec<Crate>,
) -> Result<()> {
    let version = run(rustc, workspace, &["-vV"])?;
    let host = version
        .lines()
        .find_map(|line| line.strip_prefix("host: "))
        .ok_or("rustc did not report its host target")?;
    let target = if target == "host-tuple" { host } else { target };
    let metadata: Metadata = serde_json::from_str(&run(
        cargo,
        workspace,
        &["metadata", "--format-version=1", "--locked"],
    )?)?;
    let resolved = metadata
        .resolve
        .ok_or("Cargo metadata omitted dependency resolution")?;
    let host_cfg = platform_cfg(rustc, workspace, host)?;
    let target_cfg = platform_cfg(rustc, workspace, target)?;
    let output = run(
        cargo,
        workspace,
        &[
            "check",
            "--workspace",
            "--lib",
            "--bins",
            "--locked",
            "--target",
            target,
            "--message-format=json",
        ],
    )?;

    let artifact_target = |path: &Path| {
        // Cargo puts explicit target outputs under the triple. Build-time host outputs
        // have the same profile layout without that triple.
        if path.iter().any(|component| component == OsStr::new(target)) {
            target
        } else {
            host
        }
    };
    let mut artifacts = Vec::new();
    let mut scripts = BTreeMap::<(PackageId, &str), BuildScript>::new();
    for message in Message::parse_stream(output.as_bytes()) {
        match message? {
            Message::CompilerArtifact(artifact) if !artifact.target.is_custom_build() => {
                artifacts.push(artifact);
            }
            Message::BuildScriptExecuted(script) => {
                let key = (
                    script.package_id.clone(),
                    artifact_target(script.out_dir.as_std_path()),
                );
                if let Some(previous) = scripts.insert(key, script.clone()) {
                    if previous != script {
                        return Err(format!(
                            "multiple build-script outputs for {}",
                            script.package_id
                        )
                        .into());
                    }
                }
            }
            Message::CompilerMessage(message) => {
                if let Some(rendered) = message.message.rendered {
                    eprint!("{rendered}");
                }
            }
            _ => {}
        }
    }
    let platform = |artifact: &Artifact| {
        if artifact.target.is_proc_macro() {
            host
        } else {
            artifact
                .filenames
                .first()
                .map_or(target, |file| artifact_target(file.as_std_path()))
        }
    };

    let base = crates.len();
    let mut libraries = BTreeMap::new();
    for (index, artifact) in artifacts.iter().enumerate() {
        if !artifact.target.is_bin()
            && libraries
                .insert((&artifact.package_id, platform(artifact)), base + index)
                .is_some()
        {
            return Err(format!(
                "multiple library artifacts for {} on {}",
                artifact.package_id,
                platform(artifact)
            )
            .into());
        }
    }
    if artifacts.is_empty() {
        return Err("Cargo did not report any library or binary artifacts".into());
    }

    for artifact in &artifacts {
        let id = &artifact.package_id;
        let artifact_platform = platform(artifact);
        let cfgs = if artifact_platform == host {
            &host_cfg
        } else {
            &target_cfg
        };
        let node = resolved
            .nodes
            .iter()
            .find(|node| &node.id == id)
            .ok_or_else(|| format!("Cargo metadata omitted {id}"))?;
        let package = metadata
            .packages
            .iter()
            .find(|package| &package.id == id)
            .ok_or_else(|| format!("Cargo metadata omitted {id}"))?;
        let mut deps = Vec::new();
        for dep in &node.deps {
            if !dep.dep_kinds.iter().any(|kind| {
                kind.kind == DependencyKind::Normal
                    && kind
                        .target
                        .as_ref()
                        .is_none_or(|target| target.matches(artifact_platform, cfgs))
            }) {
                continue;
            }
            let index = libraries.get(&(&dep.pkg, artifact_platform)).or_else(|| {
                let index = libraries.get(&(&dep.pkg, host))?;
                let artifact = artifacts.get(*index - base)?;
                artifact.target.is_proc_macro().then_some(index)
            });
            if let Some(&index) = index {
                deps.push(Dependency {
                    index,
                    name: dep.name.clone(),
                });
            }
        }
        if artifact.target.is_bin() {
            if let Some(&index) = libraries.get(&(id, artifact_platform)) {
                let library = &artifacts[index - base];
                deps.push(Dependency {
                    index,
                    name: library.target.name.replace('-', "_"),
                });
            }
        }

        let mut cfg = artifact
            .features
            .iter()
            .map(|feature| format!("feature={feature:?}"))
            .collect::<Vec<_>>();
        if artifact.profile.debug_assertions {
            cfg.push("debug_assertions".into());
        }
        let manifest_dir = package
            .manifest_path
            .parent()
            .ok_or("manifest has no parent")?;
        let mut env = BTreeMap::from([
            ("CARGO_MANIFEST_DIR".into(), manifest_dir.to_string()),
            ("CARGO_PKG_NAME".into(), package.name.to_string()),
            ("CARGO_PKG_VERSION".into(), package.version.to_string()),
        ]);
        if let Some(script) = scripts.get(&(id.clone(), artifact_platform)) {
            cfg.extend(script.cfgs.iter().cloned());
            env.extend(script.env.iter().cloned());
            env.insert(
                "OUT_DIR".into(),
                script
                    .out_dir
                    .as_std_path()
                    .canonicalize()?
                    .into_os_string()
                    .into_string()
                    .map_err(|_| "OUT_DIR must be UTF-8")?,
            );
        }
        let proc_macro_dylib_path = if artifact.target.is_proc_macro() {
            let file = artifact
                .filenames
                .iter()
                .find(|file| matches!(file.extension(), Some("dylib" | "dll" | "so")))
                .ok_or_else(|| format!("missing proc-macro library for {id}"))?;
            Some(file.as_std_path().canonicalize()?)
        } else {
            None
        };
        crates.push(Crate {
            display_name: artifact.target.name.clone(),
            root_module: artifact.target.src_path.as_std_path().to_owned(),
            edition: artifact.target.edition.to_string(),
            target: artifact_platform.to_owned(),
            is_workspace_member: metadata.workspace_members.contains(id)
                || package.source.is_none(),
            deps,
            cfg,
            env,
            proc_macro_dylib_path,
            is_proc_macro: artifact.target.is_proc_macro(),
            source: None,
        });
    }
    Ok(())
}

fn platform_cfg(rustc: &OsStr, workspace: &Path, target: &str) -> Result<Vec<cargo_platform::Cfg>> {
    run(rustc, workspace, &["--print", "cfg", "--target", target])?
        .lines()
        .map(|line| line.parse().map_err(Into::into))
        .collect()
}

fn add_source_roots(crates: &mut [Crate]) {
    let mut roots = BTreeMap::<PathBuf, BTreeSet<PathBuf>>::new();
    for krate in crates.iter() {
        if let (Some(dir), Some(out)) = (krate.root_module.parent(), krate.env.get("OUT_DIR")) {
            roots
                .entry(dir.to_owned())
                .or_default()
                .extend([dir.to_owned(), out.into()]);
        }
    }
    for krate in crates {
        if let Some(include_dirs) = krate.root_module.parent().and_then(|dir| roots.get(dir)) {
            krate.source = Some(Source {
                include_dirs: include_dirs.clone(),
                exclude_dirs: Vec::new(),
            });
        }
    }
}
