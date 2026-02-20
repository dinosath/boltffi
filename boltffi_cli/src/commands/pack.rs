use std::path::{Path, PathBuf};
use std::process::Command;

use boltffi_bindgen::JavaBackend;

use crate::build::{BuildOptions, Builder, OutputCallback, all_successful, failed_targets};
use crate::commands::generate::{GenerateOptions, GenerateTarget, generate_java_for_maven, run_generate_with_output};
use crate::config::{
    Config, SpmDistribution, SpmLayout, WasmNpmTarget, WasmOptimizeLevel, WasmOptimizeOnMissing,
    WasmProfile,
};
use crate::error::{CliError, Result};
use crate::pack::{
    AndroidPackager, JavaMavenPackager, SpmPackageGenerator, XcframeworkBuilder, compute_checksum,
};
use crate::reporter::{Reporter, Step};
use crate::target::{BuiltLibrary, Platform};

pub enum PackCommand {
    All(PackAllOptions),
    Apple(PackAppleOptions),
    Android(PackAndroidOptions),
    Maven(PackMavenOptions),
    Wasm(PackWasmOptions),
}

pub struct PackAllOptions {
    pub release: bool,
    pub regenerate: bool,
    pub no_build: bool,
}

pub struct PackAppleOptions {
    pub release: bool,
    pub version: Option<String>,
    pub regenerate: bool,
    pub no_build: bool,
    pub spm_only: bool,
    pub xcframework_only: bool,
    pub layout: Option<SpmLayout>,
}

pub struct PackAndroidOptions {
    pub release: bool,
    pub regenerate: bool,
    pub no_build: bool,
}

pub struct PackMavenOptions {
    pub release: bool,
    pub regenerate: bool,
    pub no_build: bool,
}

pub struct PackWasmOptions {
    pub release: bool,
    pub regenerate: bool,
    pub no_build: bool,
}

pub fn run_pack(config: &Config, command: PackCommand, reporter: &Reporter) -> Result<()> {
    match command {
        PackCommand::All(options) => pack_all(config, options, reporter),
        PackCommand::Apple(options) => pack_apple(config, options, reporter),
        PackCommand::Android(options) => pack_android(config, options, reporter),
        PackCommand::Maven(options) => pack_java(config, options, reporter),
        PackCommand::Wasm(options) => pack_wasm(config, options, reporter),
    }
}

fn pack_all(config: &Config, options: PackAllOptions, reporter: &Reporter) -> Result<()> {
    let mut packed_any = false;

    if config.is_apple_enabled() {
        pack_apple(
            config,
            PackAppleOptions {
                release: options.release,
                version: None,
                regenerate: options.regenerate,
                no_build: options.no_build,
                spm_only: false,
                xcframework_only: false,
                layout: None,
            },
            reporter,
        )?;
        packed_any = true;
    }

    if config.is_android_enabled() {
        pack_android(
            config,
            PackAndroidOptions {
                release: options.release,
                regenerate: options.regenerate,
                no_build: options.no_build,
            },
            reporter,
        )?;
        packed_any = true;

        pack_java(
            config,
            PackMavenOptions {
                release: options.release,
                regenerate: options.regenerate,
                no_build: options.no_build,
            },
            reporter,
        )?;
    }

    if config.is_wasm_enabled() {
        pack_wasm(
            config,
            PackWasmOptions {
                release: options.release,
                regenerate: options.regenerate,
                no_build: options.no_build,
            },
            reporter,
        )?;
        packed_any = true;
    }

    if !packed_any {
        reporter.warning("no targets enabled in boltffi.toml");
    }

    reporter.finish();
    Ok(())
}

fn pack_apple(config: &Config, options: PackAppleOptions, reporter: &Reporter) -> Result<()> {
    if !config.is_apple_enabled() {
        return Err(CliError::CommandFailed {
            command: "targets.apple.enabled = false".to_string(),
            status: None,
        });
    }

    reporter.section("🍎", "Packing Apple");

    if !config.apple_include_macos() {
        reporter.warning("macOS excluded (targets.apple.include_macos = false)");
    }

    if options.spm_only && options.xcframework_only {
        return Err(CliError::CommandFailed {
            command: "cannot combine --spm-only and --xcframework-only".to_string(),
            status: None,
        });
    }

    if !options.no_build {
        let step = reporter.step("Building Apple targets");
        build_apple_targets(config, options.release, &step)?;
        step.finish_success();
    }

    let layout = options.layout.unwrap_or_else(|| config.apple_spm_layout());
    let package_root = config.apple_spm_output();

    if options.regenerate {
        let step = reporter.step("Generating Apple bindings");
        generate_apple_bindings(config, layout, &package_root)?;
        step.finish_success();
    }

    let libraries = discover_built_libraries(&config.crate_artifact_name(), options.release);
    let apple_libraries: Vec<_> = libraries
        .into_iter()
        .filter(|lib| lib.target.platform().is_apple())
        .collect();

    if apple_libraries.is_empty() {
        return Err(CliError::NoLibrariesFound {
            platform: "Apple".to_string(),
        });
    }

    let headers_dir = config.apple_header_output();
    if !headers_dir.exists() {
        return Err(CliError::FileNotFound(headers_dir));
    }

    let should_build_xcframework = !options.spm_only;
    let should_generate_spm = !options.xcframework_only;

    let xcframework_output = if should_build_xcframework {
        let step = reporter.step("Creating xcframework");
        let output = XcframeworkBuilder::new(config, apple_libraries.clone(), headers_dir.clone())
            .build_with_zip()?;
        step.finish_success();
        Some(output)
    } else {
        None
    };

    if should_generate_spm {
        let (checksum, version) = match config.apple_spm_distribution() {
            SpmDistribution::Local => (None, None),
            SpmDistribution::Remote => {
                let checksum = xcframework_output
                    .as_ref()
                    .and_then(|o| o.checksum.clone())
                    .map(Ok)
                    .unwrap_or_else(|| {
                        let step = reporter.step("Computing checksum");
                        let result = existing_xcframework_checksum(config);
                        step.finish_success();
                        result
                    })?;
                let version = options
                    .version
                    .or_else(detect_version)
                    .unwrap_or_else(|| "0.1.0".to_string());
                (Some(checksum), Some(version))
            }
        };

        if config.apple_spm_skip_package_swift() {
            reporter.warning("Skipping Package.swift (skip_package_swift = true)");
        } else {
            let generator = match config.apple_spm_distribution() {
                SpmDistribution::Local => SpmPackageGenerator::new_local(config, layout),
                SpmDistribution::Remote => {
                    let checksum = checksum.ok_or_else(|| CliError::CommandFailed {
                        command: "remote SPM requires checksum".to_string(),
                        status: None,
                    })?;
                    let version = version.ok_or_else(|| CliError::CommandFailed {
                        command: "remote SPM requires version".to_string(),
                        status: None,
                    })?;
                    SpmPackageGenerator::new_remote(config, checksum, version, layout)
                }
            };

            let step = reporter.step("Generating Package.swift");
            let package_path = generator.generate()?;
            step.finish_success_with(&format!("{}", package_path.display()));
        }
    }

    Ok(())
}

fn pack_wasm(config: &Config, options: PackWasmOptions, reporter: &Reporter) -> Result<()> {
    if !config.is_wasm_enabled() {
        return Err(CliError::CommandFailed {
            command: "targets.wasm.enabled = false".to_string(),
            status: None,
        });
    }
    if config.wasm_npm_generate_package_json() && config.wasm_npm_package_name().is_none() {
        return Err(CliError::CommandFailed {
            command: "targets.wasm.npm.package_name is required for pack wasm".to_string(),
            status: None,
        });
    }

    reporter.section("🌐", "Packing WASM");

    let profile = if options.release {
        WasmProfile::Release
    } else {
        config.wasm_profile()
    };

    if !options.no_build {
        let step = reporter.step("Building WASM target");
        build_wasm_target(config, profile, &step)?;
        step.finish_success();
    }

    let wasm_artifact_path = config.wasm_artifact_path(profile);
    if !wasm_artifact_path.exists() {
        return Err(CliError::FileNotFound(wasm_artifact_path));
    }

    if config.wasm_optimize_enabled(profile) {
        let step = reporter.step("Optimizing WASM binary");
        optimize_wasm_binary(config, &wasm_artifact_path)?;
        step.finish_success();
    }

    if options.regenerate {
        let step = reporter.step("Generating TypeScript bindings");
        run_generate_with_output(
            config,
            GenerateOptions {
                target: GenerateTarget::Typescript,
                output: Some(config.wasm_typescript_output()),
            },
        )?;
        step.finish_success();
    }

    let npm_output = config.wasm_npm_output();
    std::fs::create_dir_all(&npm_output).map_err(|source| CliError::CreateDirectoryFailed {
        path: npm_output.clone(),
        source,
    })?;

    let module_name = config.wasm_typescript_module_name();
    let packaged_wasm_path = npm_output.join(format!("{}_bg.wasm", module_name));
    std::fs::copy(&wasm_artifact_path, &packaged_wasm_path).map_err(|source| {
        CliError::CopyFailed {
            from: wasm_artifact_path.clone(),
            to: packaged_wasm_path.clone(),
            source,
        }
    })?;

    let generated_typescript_source = config
        .wasm_typescript_output()
        .join(format!("{}.ts", module_name));
    if !generated_typescript_source.exists() {
        return Err(CliError::FileNotFound(generated_typescript_source));
    }

    let step = reporter.step("Transpiling TypeScript bindings");
    transpile_typescript_bundle(config, &generated_typescript_source, &npm_output)?;
    step.finish_success();

    let generated_node_typescript_source = config
        .wasm_typescript_output()
        .join(format!("{}_node.ts", module_name));
    if generated_node_typescript_source.exists() {
        let step = reporter.step("Transpiling Node.js bindings");
        transpile_typescript_bundle(config, &generated_node_typescript_source, &npm_output)?;
        step.finish_success();
    }

    let enabled_targets = config.wasm_npm_targets();
    let step = reporter.step("Generating WASM loader entrypoints");
    generate_wasm_loader_entrypoints(&module_name, &enabled_targets, &npm_output)?;
    step.finish_success();

    if config.wasm_npm_generate_package_json() {
        let step = reporter.step("Generating package.json");
        let package_json_path =
            generate_wasm_package_json(config, &module_name, &enabled_targets, &npm_output)?;
        step.finish_success_with(&format!("{}", package_json_path.display()));
    }

    if config.wasm_npm_generate_readme() {
        let step = reporter.step("Generating README.md");
        let readme_path =
            generate_wasm_readme(config, &module_name, &enabled_targets, &npm_output)?;
        step.finish_success_with(&format!("{}", readme_path.display()));
    }

    Ok(())
}

fn pack_android(config: &Config, options: PackAndroidOptions, reporter: &Reporter) -> Result<()> {
    if !config.is_android_enabled() {
        return Err(CliError::CommandFailed {
            command: "targets.android.enabled = false".to_string(),
            status: None,
        });
    }

    reporter.section("🤖", "Packing Android");

    if !options.no_build {
        let step = reporter.step("Building Android targets");
        build_android_targets(config, options.release, &step)?;
        step.finish_success();
    }

    if options.regenerate {
        let step = reporter.step("Generating Kotlin bindings");
        run_generate_with_output(
            config,
            GenerateOptions {
                target: GenerateTarget::Kotlin,
                output: Some(config.android_kotlin_output()),
            },
        )?;
        step.finish_success();

        let step = reporter.step("Generating C header");
        run_generate_with_output(
            config,
            GenerateOptions {
                target: GenerateTarget::Header,
                output: Some(config.android_header_output()),
            },
        )?;
        step.finish_success();
    }

    let libraries = discover_built_libraries(&config.crate_artifact_name(), options.release);
    let android_libraries: Vec<_> = libraries
        .into_iter()
        .filter(|lib| lib.target.platform() == Platform::Android)
        .collect();

    if android_libraries.is_empty() {
        return Err(CliError::NoLibrariesFound {
            platform: "Android".to_string(),
        });
    }

    let packager = AndroidPackager::new(config, android_libraries, options.release);
    let step = reporter.step("Packaging jniLibs");
    packager.package()?;
    step.finish_success();

    Ok(())
}

fn pack_java(config: &Config, options: PackMavenOptions, reporter: &Reporter) -> Result<()> {
    if !config.is_maven_enabled() {
        return Err(CliError::CommandFailed {
            command: "targets.maven.enabled = false".to_string(),
            status: None,
        });
    }

    reporter.section("☕", "Packing Java Maven");

    let output_root = config.maven_java_maven_output();
    let java_src_dir = output_root.join("src").join("main").join("java");
    let c_src_dir = output_root.join("src").join("main").join("c");
    let resources_dir = output_root.join("src").join("main").join("resources");

    // Collect the explicit target triples (if any) from config.
    let explicit_targets: Option<Vec<String>> =
        config.maven_native_targets().map(|s| s.to_vec());

    // Build native libraries.
    if !options.no_build {
        match &explicit_targets {
            None => {
                let step = reporter.step("Building host library");
                build_java_native_target(config, None, options.release, &step)?;
                step.finish_success();
            }
            Some(targets) => {
                for triple in targets {
                    let step = reporter.step(&format!("Building library [{}]", triple));
                    build_java_native_target(config, Some(triple), options.release, &step)?;
                    step.finish_success();
                }
            }
        }
    }

    // Bundle each native library into src/main/resources/native/<platform>/.
    if config.maven_bundle_native() {
        let step = reporter.step("Bundling native libraries into resources");
        match &explicit_targets {
            None => {
                // Host build — detect the host triple to derive the resource path.
                match get_host_triple() {
                    Some(host_triple) => {
                        copy_native_lib_to_resources(
                            config.library_name(),
                            None,
                            &host_triple,
                            options.release,
                            &resources_dir,
                        )?;
                    }
                    None => {
                        if step.is_verbose() {
                            println!(
                                "      warning: could not detect host triple; \
                                 skipping native lib bundling"
                            );
                        }
                    }
                }
            }
            Some(targets) => {
                for triple in targets {
                    copy_native_lib_to_resources(
                        config.library_name(),
                        Some(triple),
                        triple,
                        options.release,
                        &resources_dir,
                    )?;
                }
            }
        }
        step.finish_success();
    }

    if options.regenerate {
        let step = reporter.step("Generating Java bindings");
        generate_java_for_maven(config, Some(java_src_dir.clone()))?;
        step.finish_success();

        let step = reporter.step("Generating C header");
        run_generate_with_output(
            config,
            GenerateOptions {
                target: GenerateTarget::Header,
                output: Some(c_src_dir.clone()),
            },
        )?;
        step.finish_success();
    }

    let backend = config.maven_java_backend().unwrap_or(JavaBackend::FFM);
    let packager = JavaMavenPackager::new(config, backend);
    let step = reporter.step("Packaging Maven module");
    packager.package()?;
    move_jni_glue(&java_src_dir, &c_src_dir)?;
    step.finish_success();

    Ok(())
}

fn move_jni_glue(java_src_dir: &Path, c_src_dir: &Path) -> Result<()> {
    let jni_dir = java_src_dir.join("jni");
    let jni_glue_path = jni_dir.join("jni_glue.c");

    if jni_glue_path.exists() {
        std::fs::create_dir_all(c_src_dir).map_err(|source| CliError::CreateDirectoryFailed {
            path: c_src_dir.to_path_buf(),
            source,
        })?;

        let dest_path = c_src_dir.join("jni_glue.c");
        std::fs::rename(&jni_glue_path, &dest_path).map_err(|source| CliError::WriteFailed {
            path: dest_path.clone(),
            source,
        })?;
    }

    if jni_dir.exists() {
        let mut entries = std::fs::read_dir(&jni_dir).map_err(|source| CliError::ReadFailed {
            path: jni_dir.clone(),
            source,
        })?;
        if entries.next().is_none() {
            std::fs::remove_dir(&jni_dir).map_err(|source| CliError::WriteFailed {
                path: jni_dir.clone(),
                source,
            })?;
        }
    }

    Ok(())
}

fn build_apple_targets(config: &Config, release: bool, step: &Step) -> Result<()> {
    let on_output: Option<OutputCallback> = if step.is_verbose() {
        Some(Box::new(|line: &str| {
            print_cargo_line(line);
        }))
    } else {
        None
    };

    let build_options = BuildOptions {
        release,
        package: Some(config.library_name().to_string()),
        on_output,
    };
    let builder = Builder::new(config, build_options);

    let mut results = builder.build_ios()?;
    if config.apple_include_macos() {
        results.extend(builder.build_macos()?);
    }

    if all_successful(&results) {
        return Ok(());
    }

    let failed = failed_targets(&results);
    Err(CliError::BuildFailed { targets: failed })
}

fn print_cargo_line(line: &str) {
    use console::style;
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with("Fresh") {
        return;
    }

    if trimmed.starts_with("Compiling") {
        println!("      {}", style(trimmed).green());
    } else if trimmed.starts_with("Finished") {
        println!("      {}", style(trimmed).green().bold());
    } else if trimmed.starts_with("warning:") {
        println!("      {}", style(trimmed).yellow());
    } else if trimmed.starts_with("error") {
        println!("      {}", style(trimmed).red().bold());
    } else if trimmed.starts_with("Checking") {
        println!("      {}", style(trimmed).green());
    } else if trimmed.starts_with("Building") {
        println!("      {}", style(trimmed).cyan());
    } else {
        println!("      {}", style(trimmed).dim());
    }
}

fn build_android_targets(config: &Config, release: bool, step: &Step) -> Result<()> {
    let on_output: Option<OutputCallback> = if step.is_verbose() {
        Some(Box::new(|line: &str| print_cargo_line(line)))
    } else {
        None
    };

    let build_options = BuildOptions {
        release,
        package: Some(config.library_name().to_string()),
        on_output,
    };
    let builder = Builder::new(config, build_options);
    let results = builder.build_android()?;

    if all_successful(&results) {
        return Ok(());
    }

    let failed = failed_targets(&results);
    Err(CliError::BuildFailed { targets: failed })
}

/// Builds the native library for a specific target triple (or the host if `target` is `None`).
fn build_java_native_target(
    config: &Config,
    target: Option<&str>,
    release: bool,
    step: &Step,
) -> Result<()> {
    let mut command = Command::new("cargo");
    command.arg("build");

    if let Some(triple) = target {
        command.arg("--target").arg(triple);
    }
    if release {
        command.arg("--release");
    }
    command.arg("-p").arg(config.library_name());

    if step.is_verbose() {
        println!("      {:?}", command);
    }

    let status = command.status().map_err(|_| CliError::CommandFailed {
        command: "cargo build".to_string(),
        status: None,
    })?;

    if status.success() {
        Ok(())
    } else {
        Err(CliError::CommandFailed {
            command: "cargo build".to_string(),
            status: status.code(),
        })
    }
}

/// Queries `rustc -vV` to determine the current host target triple.
fn get_host_triple() -> Option<String> {
    let output = Command::new("rustc").args(["-vV"]).output().ok()?;
    let stdout = String::from_utf8(output.stdout).ok()?;
    stdout
        .lines()
        .find(|l| l.starts_with("host:"))
        .and_then(|l| l.split_once(':'))
        .map(|(_, v)| v.trim().to_string())
}

/// Maps a Rust target triple to the platform directory key used inside
/// `src/main/resources/native/`, e.g. `aarch64-apple-darwin` → `darwin-aarch64`.
fn triple_to_platform_dir(triple: &str) -> String {
    let arch = if triple.starts_with("aarch64") {
        "aarch64"
    } else if triple.starts_with("x86_64") || triple.starts_with("x86") {
        "x86_64"
    } else {
        "universal"
    };
    if triple.contains("apple") || triple.contains("darwin") {
        format!("darwin-{}", arch)
    } else if triple.contains("linux") {
        format!("linux-{}", arch)
    } else if triple.contains("windows") {
        format!("windows-{}", arch)
    } else {
        format!("{}-{}", triple, arch)
    }
}

/// Returns the platform-specific filename for a native library, e.g.
/// `libfoo.dylib` on macOS, `libfoo.so` on Linux, `foo.dll` on Windows.
/// Hyphens in `lib_name` are replaced with underscores to match Rust's output convention.
fn native_lib_filename(lib_name: &str, triple: &str) -> String {
    // Rust replaces hyphens with underscores when naming the output file.
    let normalized = lib_name.replace('-', "_");
    if triple.contains("windows") {
        format!("{}.dll", normalized)
    } else if triple.contains("apple") || triple.contains("darwin") {
        format!("lib{}.dylib", normalized)
    } else {
        format!("lib{}.so", normalized)
    }
}

/// Copies a freshly-built native library into
/// `<resources_dir>/native/<platform>/<filename>`.
///
/// * `explicit_target` — the `--target` triple used during `cargo build` (`None` = host)
/// * `actual_triple`   — the canonical triple for filename/platform-dir derivation
fn copy_native_lib_to_resources(
    lib_name: &str,
    explicit_target: Option<&str>,
    actual_triple: &str,
    release: bool,
    resources_dir: &Path,
) -> Result<()> {
    let platform_dir = triple_to_platform_dir(actual_triple);
    let filename = native_lib_filename(lib_name, actual_triple);
    let profile = if release { "release" } else { "debug" };

    let src_path = if let Some(triple) = explicit_target {
        PathBuf::from("target").join(triple).join(profile).join(&filename)
    } else {
        PathBuf::from("target").join(profile).join(&filename)
    };

    let dest_dir = resources_dir.join("native").join(&platform_dir);
    std::fs::create_dir_all(&dest_dir).map_err(|source| CliError::CreateDirectoryFailed {
        path: dest_dir.clone(),
        source,
    })?;

    let dest_path = dest_dir.join(&filename);
    std::fs::copy(&src_path, &dest_path).map_err(|source| CliError::WriteFailed {
        path: dest_path.clone(),
        source,
    })?;

    Ok(())
}


fn build_wasm_target(config: &Config, profile: WasmProfile, step: &Step) -> Result<()> {
    let on_output: Option<OutputCallback> = if step.is_verbose() {
        Some(Box::new(|line: &str| print_cargo_line(line)))
    } else {
        None
    };

    let build_options = BuildOptions {
        release: matches!(profile, WasmProfile::Release),
        package: Some(config.library_name().to_string()),
        on_output,
    };
    let builder = Builder::new(config, build_options);
    let results = builder.build_wasm_with_triple(config.wasm_triple())?;

    if all_successful(&results) {
        return Ok(());
    }

    let failed = failed_targets(&results);
    Err(CliError::BuildFailed { targets: failed })
}

fn generate_apple_bindings(config: &Config, layout: SpmLayout, package_root: &Path) -> Result<()> {
    let swift_output_dir = match layout {
        SpmLayout::Bundled => config
            .apple_spm_wrapper_sources()
            .map(|path| package_root.join(path).join("BoltFFI"))
            .unwrap_or_else(|| package_root.join("Sources").join("BoltFFI")),
        SpmLayout::FfiOnly => package_root.join("Sources").join("BoltFFI"),
        SpmLayout::Split => config.apple_swift_output().join("BoltFFI"),
    };

    run_generate_with_output(
        config,
        GenerateOptions {
            target: GenerateTarget::Swift,
            output: Some(swift_output_dir),
        },
    )?;

    run_generate_with_output(
        config,
        GenerateOptions {
            target: GenerateTarget::Header,
            output: Some(config.apple_header_output()),
        },
    )?;

    Ok(())
}

fn optimize_wasm_binary(config: &Config, wasm_path: &Path) -> Result<()> {
    let optimize_level_flag = match config.wasm_optimize_level() {
        WasmOptimizeLevel::O0 => "-O0",
        WasmOptimizeLevel::O1 => "-O1",
        WasmOptimizeLevel::O2 => "-O2",
        WasmOptimizeLevel::O3 => "-O3",
        WasmOptimizeLevel::O4 => "-O4",
        WasmOptimizeLevel::Size => "-Os",
        WasmOptimizeLevel::MinSize => "-Oz",
    };

    let wasm_opt_path = match which::which("wasm-opt") {
        Ok(path) => path,
        Err(_) => {
            return match config.wasm_optimize_on_missing() {
                WasmOptimizeOnMissing::Error => Err(CliError::CommandFailed {
                    command: "wasm-opt not found in PATH".to_string(),
                    status: None,
                }),
                WasmOptimizeOnMissing::Warn => {
                    println!("warning: wasm-opt not found, skipping optimization");
                    Ok(())
                }
                WasmOptimizeOnMissing::Skip => Ok(()),
            };
        }
    };

    let optimized_path = wasm_path.with_extension("optimized.wasm");
    let mut command = Command::new(wasm_opt_path);
    command
        .arg(optimize_level_flag)
        .arg(wasm_path)
        .arg("-o")
        .arg(&optimized_path);

    if !config.wasm_optimize_strip_debug() {
        command.arg("-g");
    }

    let status = command.status().map_err(|_| CliError::CommandFailed {
        command: "wasm-opt".to_string(),
        status: None,
    })?;

    if !status.success() {
        return Err(CliError::CommandFailed {
            command: "wasm-opt".to_string(),
            status: status.code(),
        });
    }

    std::fs::rename(&optimized_path, wasm_path).map_err(|source| CliError::WriteFailed {
        path: wasm_path.to_path_buf(),
        source,
    })
}

fn transpile_typescript_bundle(
    config: &Config,
    source_file: &Path,
    output_dir: &Path,
) -> Result<()> {
    let mut command = Command::new("tsc");
    command
        .arg(source_file)
        .arg("--target")
        .arg("ES2020")
        .arg("--module")
        .arg("ES2020")
        .arg("--moduleResolution")
        .arg("bundler")
        .arg("--declaration")
        .arg("--sourceMap")
        .arg(if config.wasm_source_map_enabled() {
            "true"
        } else {
            "false"
        })
        .arg("--skipLibCheck")
        .arg("--noEmitOnError")
        .arg("false")
        .arg("--outDir")
        .arg(output_dir);

    let output = command.output().map_err(|_| CliError::CommandFailed {
        command: "tsc".to_string(),
        status: None,
    })?;

    let module_name = config.wasm_typescript_module_name();
    let javascript_path = output_dir.join(format!("{}.js", module_name));
    let declarations_path = output_dir.join(format!("{}.d.ts", module_name));
    let emitted_outputs_exist = javascript_path.exists() && declarations_path.exists();

    if output.status.success() || emitted_outputs_exist {
        return Ok(());
    }

    Err(CliError::CommandFailed {
        command: format!("tsc failed: {}", String::from_utf8_lossy(&output.stderr)),
        status: output.status.code(),
    })
}

fn generate_wasm_loader_entrypoints(
    module_name: &str,
    enabled_targets: &[WasmNpmTarget],
    output_dir: &Path,
) -> Result<()> {
    enabled_targets
        .iter()
        .try_for_each(|target| {
            let (filename, content) = match target {
                WasmNpmTarget::Bundler => (
                    "bundler.js",
                    format!(
                        "import init from \"./{module}.js\";\nexport * from \"./{module}.js\";\nexport {{ default as init }} from \"./{module}.js\";\nexport const initialized = (async () => {{\n  const response = await fetch(new URL(\"./{module}_bg.wasm\", import.meta.url));\n  await init(response);\n}})();\n",
                        module = module_name
                    ),
                ),
                WasmNpmTarget::Web => (
                    "web.js",
                    format!(
                        "import init from \"./{module}.js\";\nexport * from \"./{module}.js\";\nexport {{ default as init }} from \"./{module}.js\";\nexport const initialized = (async () => {{\n  const response = await fetch(new URL(\"./{module}_bg.wasm\", import.meta.url));\n  await init(response);\n}})();\n",
                        module = module_name
                    ),
                ),
                WasmNpmTarget::Nodejs => (
                    "node.js",
                    format!(
                        "export * from \"./{module}_node.js\";\nexport {{ default, initialized }} from \"./{module}_node.js\";\n",
                        module = module_name
                    ),
                ),
            };

            let path = output_dir.join(filename);
            std::fs::write(&path, content).map_err(|source| CliError::WriteFailed {
                path,
                source,
            })
        })
}

fn generate_wasm_package_json(
    config: &Config,
    module_name: &str,
    enabled_targets: &[WasmNpmTarget],
    output_dir: &Path,
) -> Result<PathBuf> {
    let package_name = config
        .wasm_npm_package_name()
        .ok_or_else(|| CliError::CommandFailed {
            command: "targets.wasm.npm.package_name is required for pack wasm".to_string(),
            status: None,
        })?;
    let package_version = config
        .wasm_npm_version()
        .unwrap_or_else(|| "0.1.0".to_string());

    let has_bundler = enabled_targets.contains(&WasmNpmTarget::Bundler);
    let has_web = enabled_targets.contains(&WasmNpmTarget::Web);
    let has_node = enabled_targets.contains(&WasmNpmTarget::Nodejs);
    let default_entry = if has_bundler {
        "./bundler.js"
    } else if has_web {
        "./web.js"
    } else {
        "./node.js"
    };

    let mut export_map = serde_json::Map::new();
    export_map.insert(
        "types".to_string(),
        serde_json::Value::String(format!("./{}.d.ts", module_name)),
    );
    if has_web {
        export_map.insert(
            "browser".to_string(),
            serde_json::Value::String("./web.js".to_string()),
        );
    }
    if has_node {
        export_map.insert(
            "node".to_string(),
            serde_json::Value::String("./node.js".to_string()),
        );
    }
    export_map.insert(
        "default".to_string(),
        serde_json::Value::String(default_entry.to_string()),
    );

    let runtime_package = config.wasm_runtime_package();
    let runtime_version = config.wasm_runtime_version();
    let mut dependencies = serde_json::Map::new();
    dependencies.insert(runtime_package, serde_json::Value::String(runtime_version));

    let package_json = serde_json::json!({
        "name": package_name,
        "version": package_version,
        "type": "module",
        "exports": {
            ".": serde_json::Value::Object(export_map)
        },
        "types": format!("./{}.d.ts", module_name),
        "files": [
            format!("{}.js", module_name),
            format!("{}.d.ts", module_name),
            format!("{}_bg.wasm", module_name),
            "bundler.js",
            "web.js",
            "node.js"
        ],
        "dependencies": serde_json::Value::Object(dependencies)
    });

    let mut package_json_object =
        package_json
            .as_object()
            .cloned()
            .ok_or_else(|| CliError::CommandFailed {
                command: "failed to construct package.json payload".to_string(),
                status: None,
            })?;
    if let Some(license) = config.wasm_npm_license() {
        package_json_object.insert("license".to_string(), serde_json::Value::String(license));
    }
    if let Some(repository) = config.wasm_npm_repository() {
        package_json_object.insert(
            "repository".to_string(),
            serde_json::Value::String(repository),
        );
    }

    let rendered = serde_json::to_string_pretty(&serde_json::Value::Object(package_json_object))
        .map_err(|source| CliError::CommandFailed {
            command: format!("failed to serialize package.json: {}", source),
            status: None,
        })?;
    let package_json_path = output_dir.join("package.json");
    std::fs::write(&package_json_path, rendered).map_err(|source| CliError::WriteFailed {
        path: package_json_path.clone(),
        source,
    })?;

    Ok(package_json_path)
}

fn generate_wasm_readme(
    config: &Config,
    module_name: &str,
    enabled_targets: &[WasmNpmTarget],
    output_dir: &Path,
) -> Result<PathBuf> {
    let package_name = config.wasm_npm_package_name().unwrap_or(module_name);
    let targets_text = enabled_targets
        .iter()
        .map(|target| match target {
            WasmNpmTarget::Bundler => "bundler",
            WasmNpmTarget::Web => "web",
            WasmNpmTarget::Nodejs => "nodejs",
        })
        .collect::<Vec<_>>()
        .join(", ");
    let content = format!(
        "# {package_name}\n\nGenerated by boltffi.\n\nEnabled wasm npm targets: {targets_text}\n\n```ts\nimport {{ initialized }} from \"{package_name}\";\nawait initialized;\n```\n"
    );

    let readme_path = output_dir.join("README.md");
    std::fs::write(&readme_path, content).map_err(|source| CliError::WriteFailed {
        path: readme_path.clone(),
        source,
    })?;

    Ok(readme_path)
}

fn discover_built_libraries(crate_artifact_name: &str, release: bool) -> Vec<BuiltLibrary> {
    BuiltLibrary::discover(&PathBuf::from("target"), crate_artifact_name, release)
}

fn existing_xcframework_checksum(config: &Config) -> Result<String> {
    let xcframework_zip = config
        .apple_xcframework_output()
        .join(format!("{}.xcframework.zip", config.xcframework_name()));

    if xcframework_zip.exists() {
        return compute_checksum(&xcframework_zip);
    }

    Err(CliError::FileNotFound(xcframework_zip))
}

fn detect_version() -> Option<String> {
    std::fs::read_to_string("Cargo.toml")
        .ok()
        .and_then(|content| {
            content
                .lines()
                .find(|line| line.starts_with("version = "))
                .and_then(|line| {
                    line.split('=')
                        .nth(1)
                        .map(|s| s.trim().trim_matches('"').to_string())
                })
        })
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use tempfile::tempdir;

    use super::*;
    use crate::reporter::Verbosity;

    struct DirGuard {
        original: PathBuf,
    }

    impl DirGuard {
        fn new(path: &Path) -> Self {
            let original = std::env::current_dir().expect("current dir");
            std::env::set_current_dir(path).expect("set current dir");
            Self { original }
        }
    }

    impl Drop for DirGuard {
        fn drop(&mut self) {
            let _ = std::env::set_current_dir(&self.original);
        }
    }

    fn write_test_crate(root: &Path) {
        let src_dir = root.join("src");
        std::fs::create_dir_all(&src_dir).expect("create src dir");
        let lib_rs = src_dir.join("lib.rs");
        std::fs::write(
            &lib_rs,
            "#[export]\npub fn add(a: i32, b: i32) -> i32 { a + b }\n",
        )
        .expect("write lib.rs");
    }

    fn escape_path_for_toml(path: &Path) -> String {
        path.to_string_lossy().replace('\\', "\\\\")
    }

    fn config_for_java_pack(output_dir: &Path, backend: &str) -> Config {
        let output = escape_path_for_toml(output_dir);
        let toml = format!(
            r#"
[package]
name = "testlib"
version = "0.1.0"
description = "Test library"

[targets.android]
enabled = true

[targets.android.pack]
java_maven_output = "{output}"

[targets.android.kotlin]
package = "com.example.test"
module_name = "TestLib"
java_backend = "{backend}"
"#
        );
        let config: Config = toml::from_str(&toml).expect("toml parse failed");
        config.validate().expect("config validation failed");
        config
    }

    #[test]
    fn pack_java_maven_jni() {
        let temp = tempdir().expect("temp dir");
        write_test_crate(temp.path());
        let _guard = DirGuard::new(temp.path());

        let output_dir = temp.path().join("out-jni");
        let config = config_for_java_pack(&output_dir, "jni");
        let reporter = Reporter::new(Verbosity::Quiet);

        let options = PackMavenOptions {
            release: false,
            regenerate: true,
            no_build: true,
        };

        pack_java(&config, options, &reporter).expect("pack java jni");

        let java_path = output_dir
            .join("src")
            .join("main")
            .join("java")
            .join("com")
            .join("example")
            .join("test")
            .join("TestLib.java");
        let pom_path = output_dir.join("pom.xml");
        let header_path = output_dir
            .join("src")
            .join("main")
            .join("c")
            .join("testlib.h");
        let jni_glue_path = output_dir
            .join("src")
            .join("main")
            .join("c")
            .join("jni_glue.c");

        assert!(java_path.exists());
        assert!(pom_path.exists());
        assert!(header_path.exists());
        assert!(jni_glue_path.exists());

        let pom = std::fs::read_to_string(pom_path).expect("read pom");
        assert!(pom.contains("<maven.compiler.release>17</maven.compiler.release>"));
        assert!(pom.contains("<groupId>com.example.test</groupId>"));
    }

    #[test]
    fn pack_java_maven_ffm() {
        let temp = tempdir().expect("temp dir");
        write_test_crate(temp.path());
        let _guard = DirGuard::new(temp.path());

        let output_dir = temp.path().join("out-ffm");
        let config = config_for_java_pack(&output_dir, "ffm");
        let reporter = Reporter::new(Verbosity::Quiet);

        let options = PackMavenOptions {
            release: false,
            regenerate: true,
            no_build: true,
        };

        pack_java(&config, options, &reporter).expect("pack java ffm");

        let java_path = output_dir
            .join("src")
            .join("main")
            .join("java")
            .join("com")
            .join("example")
            .join("test")
            .join("TestLib.java");
        let pom_path = output_dir.join("pom.xml");
        let header_path = output_dir
            .join("src")
            .join("main")
            .join("c")
            .join("testlib.h");
        let jni_glue_path = output_dir
            .join("src")
            .join("main")
            .join("c")
            .join("jni_glue.c");

        assert!(java_path.exists());
        assert!(pom_path.exists());
        assert!(header_path.exists());
        assert!(!jni_glue_path.exists());

        let pom = std::fs::read_to_string(pom_path).expect("read pom");
        assert!(pom.contains("<maven.compiler.release>22</maven.compiler.release>"));
        assert!(pom.contains("<groupId>com.example.test</groupId>"));
    }
}
