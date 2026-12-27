//! 公開 CLI だけを使い、GUI・音声プロファイル、任意の Reml ライブラリ、アプリを順に解決する。
use reml_contracts::stdlib::v3::graphics_profile_abi;
use reml_contracts::trait_environment::{
    trait_artifact_sha256, PackageIdentity, PackageResolutionLock, ResolvedDependencyEdge,
    ResolvedPackageNode, TraitEnvironmentArtifact, PACKAGE_RESOLUTION_LOCK_SCHEMA,
};
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn identity(name: &str, source: &Path) -> Result<PackageIdentity> {
    Ok(PackageIdentity {
        name: name.into(),
        resolved_version: "0.1.0".into(),
        source_identity: format!("path:{name}"),
        checksum_sha256: format!("{:x}", Sha256::digest(fs::read(source)?)),
    })
}

fn tool(var: &str, unit: &str, name: &str) -> Result<PathBuf> {
    Ok(env::var_os(var)
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .join(unit)
                .join("target/debug")
                .join(format!("{name}{}", env::consts::EXE_SUFFIX))
        })
        .canonicalize()?)
}

fn execute(command: &mut Command) -> Result<()> {
    let status = command.status()?;
    if !status.success() {
        return Err(format!("{command:?} が {status} で終了しました").into());
    }
    Ok(())
}

#[derive(Default)]
struct Packages {
    virtual_audio: bool,
    virtual_gui: bool,
    nodes: Vec<ResolvedPackageNode>,
    imports: Vec<ResolvedDependencyEdge>,
    environments: Vec<PathBuf>,
    code: Vec<PathBuf>,
}

impl Packages {
    fn resolve(&self, work: &Path, root: PackageIdentity, command: &mut Command) -> Result<()> {
        let path = work.join(format!("{}.lock.json", root.name));
        let lock = PackageResolutionLock {
            schema: PACKAGE_RESOLUTION_LOCK_SCHEMA.into(),
            root,
            packages: self.nodes.clone(),
            direct_dependencies: self.imports.clone(),
        };
        lock.validate()?;
        fs::write(&path, serde_json::to_vec_pretty(&lock)?)?;
        command.arg("--trait-lock").arg(path);
        for env in &self.environments {
            command.arg("--trait-artifact").arg(env);
        }
        for code in &self.code {
            command.arg("--trait-code-artifact").arg(code);
        }
        Ok(())
    }

    fn add(&mut self, work: &Path, alias: &str, name: &str, source: &Path) -> Result<()> {
        let package = identity(name, source)?;
        let id = work.join(format!("{name}.identity.json"));
        let env = work.join(format!("{name}.traits.json"));
        let mut declaration = serde_json::to_value(&package)?;
        let mut command =
            Command::new(tool("REML_FRONTEND", "compiler/frontend", "reml_frontend")?);
        command
            .current_dir(work)
            .arg("--package-identity")
            .arg(&id)
            .arg("--emit-trait-artifact")
            .arg(&env);
        if let Some(abi) = graphics_profile_abi(name) {
            let provider = if self.virtual_audio && name == "reml-profile-audio"
                || self.virtual_gui && name == "reml-profile-gui"
            {
                "conformance"
            } else {
                "system"
            };
            declaration["runtime_profile"] =
                serde_json::json!({"provider": provider, "abi_variant": abi});
        } else {
            self.resolve(work, package.clone(), &mut command)?;
            let code = work.join(format!("{name}.code.json"));
            command.arg("--emit-trait-code-artifact").arg(&code);
            self.code.push(code);
        }
        fs::write(id, serde_json::to_vec_pretty(&declaration)?)?;
        let diagnostics = work.join(format!("{name}.diagnostics.json"));
        let result = execute(
            command
                .arg(source)
                .stdout(Stdio::from(fs::File::create(&diagnostics)?)),
        );
        if let Err(error) = result {
            if let Ok(report) =
                serde_json::from_slice::<serde_json::Value>(&fs::read(&diagnostics)?)
            {
                if let Some(items) = report["diagnostics"].as_array() {
                    for d in items {
                        eprintln!(
                            "{} {} {}",
                            d["primary"]["start_line"], d["code"], d["message"]
                        );
                    }
                }
            }
            return Err(error);
        }
        let artifact = TraitEnvironmentArtifact::from_json(&fs::read(&env)?)?;
        if artifact.package != package {
            return Err(format!("公開されたパッケージが {name} と一致しません").into());
        }
        self.nodes.push(ResolvedPackageNode {
            artifact_sha256: trait_artifact_sha256(&artifact)?,
            dependencies: self
                .imports
                .iter()
                .map(|edge| edge.package_id.clone())
                .collect(),
            reexported_packages: vec![],
            identity: package.clone(),
        });
        self.imports.push(ResolvedDependencyEdge {
            import_alias: alias.into(),
            package_id: package.canonical_id(),
        });
        self.environments.push(env);
        Ok(())
    }
}

fn main() -> Result<()> {
    let mut input = env::args_os().skip(1).peekable();
    const USAGE: &str = "使い方: gui_build [--virtual-audio] [--virtual-gui] [--capability ID] アプリ.reml 新しい出力先 [music.reml] [sound.reml] [graph.reml] [performance.reml] [processor.reml] [draw.reml] [scene3d.reml] [gui.reml] [game.reml] [sound_ui.reml] [sound_view.reml]";
    if input.peek().is_some_and(|s| s == "--help") {
        println!("{USAGE}");
        return Ok(());
    }
    let mut virtual_audio = false;
    let mut virtual_gui = false;
    let mut grants = Vec::new();
    loop {
        if input.next_if(|s| s == "--virtual-audio").is_some() {
            virtual_audio = true;
        } else if input.next_if(|s| s == "--virtual-gui").is_some() {
            virtual_gui = true;
        } else if input.next_if(|s| s == "--capability").is_some() {
            grants.push(
                input
                    .next()
                    .and_then(|s| s.into_string().ok())
                    .ok_or("権限の ID が必要です")?,
            );
        } else {
            break;
        }
    }
    let args: Vec<_> = input.map(PathBuf::from).collect();
    if args.len() < 2 {
        return Err(USAGE.into());
    }
    let grants: Vec<_> = grants.iter().map(String::as_str).collect();
    let binary = build_with_provider(
        &args[0],
        &args[1],
        &args[2..],
        &grants,
        virtual_audio,
        virtual_gui,
    )?;
    println!("{}", binary.display());
    Ok(())
}

#[cfg(test)]
fn build(app: &Path, directory: &Path, libraries: &[PathBuf]) -> Result<PathBuf> {
    build_with_grants(app, directory, libraries, &[])
}

#[cfg(test)]
fn build_with_grants(
    app: &Path,
    directory: &Path,
    libraries: &[PathBuf],
    grants: &[&str],
) -> Result<PathBuf> {
    build_with_provider(app, directory, libraries, grants, false, false)
}

fn build_with_provider(
    app: &Path,
    directory: &Path,
    libraries: &[PathBuf],
    grants: &[&str],
    virtual_audio: bool,
    virtual_gui: bool,
) -> Result<PathBuf> {
    let app = app.canonicalize()?;
    fs::create_dir(directory)?;
    let work = directory.canonicalize()?;
    let (packages, gui) = prepare_packages(&work, libraries, virtual_audio, virtual_gui)?;
    let mut command = Command::new(tool("REML", "tools/reml", "reml")?);
    command
        .current_dir(&work)
        .args(["build", "--engine", "aot"]);
    if gui {
        command.args(["--capability", "gui"]);
    }
    for id in grants {
        command.args(["--capability", id]);
    }
    command.arg("--emit-metadata").arg(work.join("app.json"));
    packages.resolve(&work, identity("app", &app)?, &mut command)?;
    execute(command.arg(app))?;
    let metadata: reml_contracts::build::RunArtifactMetadata =
        serde_json::from_slice(&fs::read(work.join("app.json"))?)?;
    let binary =
        Path::new(&metadata.artifact_path).join(format!("program{}", env::consts::EXE_SUFFIX));
    Ok(binary.canonicalize()?)
}

fn prepare_packages(
    work: &Path,
    libraries: &[PathBuf],
    virtual_audio: bool,
    virtual_gui: bool,
) -> Result<(Packages, bool)> {
    let mut packages = Packages {
        virtual_audio,
        virtual_gui,
        ..Packages::default()
    };
    let sound = libraries.iter().any(|path| {
        matches!(
            path.file_stem().and_then(|s| s.to_str()),
            Some("sound" | "graph" | "processor" | "performance" | "sound_ui" | "sound_view")
        )
    });
    let gui = libraries.is_empty()
        || libraries.iter().any(|path| {
            matches!(
                path.file_stem().and_then(|s| s.to_str()),
                Some("events" | "gui" | "game" | "draw" | "scene3d" | "sound_ui" | "sound_view")
            )
        });
    if gui {
        let profile = work.join("profile.reml");
        fs::write(&profile, "module Profile.Gui\n")?;
        packages.add(work, "GuiProfile", "reml-profile-gui", &profile)?;
    }
    if sound {
        let profile = work.join("audio.reml");
        fs::write(&profile, "module Profile.Audio\n")?;
        packages.add(work, "AudioProfile", "reml-profile-audio", &profile)?;
    }
    if libraries.iter().any(|path| {
        matches!(
            path.file_stem().and_then(|s| s.to_str()),
            Some("gui" | "game" | "sound_ui" | "sound_view")
        )
    }) && !libraries
        .iter()
        .any(|path| path.file_stem().and_then(|s| s.to_str()) == Some("events"))
    {
        let events = work.join("events.reml");
        fs::write(
            &events,
            include_str!("../../../libraries/packages/reml-gui/events.reml"),
        )?;
        packages.add(work, "Events", "reml-events", &events)?;
    }
    let named = |name: &str| {
        libraries
            .iter()
            .any(|path| path.file_stem().and_then(|s| s.to_str()) == Some(name))
    };
    if named("scene3d") && !named("gltf") {
        let gltf = work.join("gltf.reml");
        fs::write(
            &gltf,
            include_str!("../../../libraries/packages/reml-gltf/gltf.reml"),
        )?;
        packages.add(work, "Gltf", "reml-gltf", &gltf)?;
    }
    for library in libraries {
        let (alias, name) = match library.file_stem().and_then(|s| s.to_str()) {
            Some("events") => ("Events", "reml-events"),
            Some("gui") => ("Gui", "reml-gui"),
            Some("draw") => ("Draw", "reml-draw"),
            Some("gltf") => ("Gltf", "reml-gltf"),
            Some("scene3d") => ("Scene3d", "reml-3d"),
            Some("game") => ("Game", "reml-game"),
            Some("sound") => ("Sound", "reml-sound"),
            Some("sound_ui") => ("SoundUi", "reml-sound-ui"),
            Some("sound_view") => ("SoundView", "reml-sound-view"),
            Some("graph") => ("Graph", "reml-graph"),
            Some("processor") => ("Processor", "reml-processor"),
            Some("music") => ("Music", "reml-music"),
            Some("performance") => ("Performance", "reml-performance"),
            _ => return Err(format!("未対応のライブラリ {}", library.display()).into()),
        };
        if packages
            .imports
            .iter()
            .any(|edge| edge.import_alias == alias)
        {
            return Err(format!("{alias} を重複して指定しています").into());
        }
        packages.add(work, alias, name, &library.canonicalize()?)?;
    }
    Ok((packages, gui))
}

#[cfg(test)]
#[path = "gui_build/tests.rs"]
mod tests;
