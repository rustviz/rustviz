use std::env;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use rustviz_lib::Rustviz;
use serde_json::Value;

pub fn find_installed(
    install_root: Option<&Path>,
    cargo_home: Option<&Path>,
    path: Option<&OsStr>,
    windows: bool,
) -> Option<PathBuf> {
    let exe = format!("cargo-rv-plugin{}", env::consts::EXE_SUFFIX);
    let in_bin = |root: &Path| root.join("bin").join(&exe);
    let candidate = if let Some(root) = install_root {
        in_bin(root)
    } else if let Some(candidate) = cargo_home.map(in_bin).filter(|p| p.is_file()) {
        candidate
    } else if windows {
        // Cargo can prepend both target-dir and build-dir entries to PATH.
        // Neither belongs to the install, and they can live under different roots.
        return None;
    } else {
        env::split_paths(path?).map(|dir| dir.join(&exe)).find(|p| p.is_file())?
    };
    candidate.canonicalize().ok().filter(|p| p.is_file())
}

pub fn installed_path() -> &'static Path {
    static INSTALLED: OnceLock<PathBuf> = OnceLock::new();
    INSTALLED.get_or_init(|| {
        let root = env::var_os("CARGO_INSTALL_ROOT").map(PathBuf::from);
        let home = env::var_os("CARGO_HOME").map(PathBuf::from)
            .or_else(|| env::home_dir().map(|home| home.join(".cargo")));
        find_installed(root.as_deref(), home.as_deref(), env::var_os("PATH").as_deref(), cfg!(windows))
            .expect("Install the plugin with `cargo install --path rustviz-plugin --locked` before `cargo test`. For a custom install root, set CARGO_INSTALL_ROOT.")
    })
}

/// The toolchain's library directory, which `cargo-rv-plugin` (linked against
/// `librustc_driver`) needs on the loader path. `cargo rv-plugin` gets it from
/// rustup's proxy; invoking the installed binary by path (#2002) does not, so a
/// test binary run outside `cargo test` (e.g. by progen) could not start it.
fn toolchain_lib_dir() -> Option<&'static Path> {
    static DIR: OnceLock<Option<PathBuf>> = OnceLock::new();
    DIR.get_or_init(|| {
        let out = Command::new("rustc").args(["--print", "sysroot"]).output().ok()?;
        let sysroot = PathBuf::from(String::from_utf8(out.stdout).ok()?.trim());
        Some(sysroot.join(if cfg!(windows) { "bin" } else { "lib" }))
    }).as_deref()
}

fn add_toolchain_libs(cmd: &mut Command) {
    let Some(dir) = toolchain_lib_dir() else { return };
    let var = if cfg!(windows) { "PATH" } else if cfg!(target_os = "macos") { "DYLD_FALLBACK_LIBRARY_PATH" } else { "LD_LIBRARY_PATH" };
    let mut paths = vec![dir.to_path_buf()];
    if let Some(old) = env::var_os(var) { paths.extend(env::split_paths(&old)); }
    if let Ok(joined) = env::join_paths(paths) { cmd.env(var, joined); }
}

pub fn command_at(plugin: &Path) -> Command {
    let mut cmd = Command::new(plugin);
    add_toolchain_libs(&mut cmd);
    // rustc_plugin expects Cargo's external-subcommand argv.
    cmd.arg("rv-plugin")
        .env_remove("CARGO_TARGET_DIR")
        .env_remove("CARGO_BUILD_TARGET_DIR")
        .env_remove("CARGO_BUILD_BUILD_DIR");
    cmd
}

pub fn command() -> Command {
    command_at(installed_path())
}

pub fn ensure_installed() {
    static CHECKED: OnceLock<()> = OnceLock::new();
    CHECKED.get_or_init(|| {
        let ok = command()
            .arg("--help")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success());
        assert!(ok, "Could not run the installed plugin at {:?}", installed_path());
    });
}

pub fn check_fact_errors(facts: Option<&Value>) -> Result<(), String> {
    let errors = facts.and_then(|f| f.get("errors")).and_then(Value::as_array)
        .ok_or("the plugin gave no facts.errors array (RV3_FACTS)")?;
    if !errors.is_empty() {
        return Err(format!("the fact layer failed: {errors:?}"));
    }
    Ok(())
}

pub fn render(src: &str) -> Result<Rustviz, Box<dyn std::error::Error>> {
    render_with(src, command())
}

pub fn render_with(src: &str, mut cmd: Command) -> Result<Rustviz, Box<dyn std::error::Error>> {
    cmd.env("RV3_FACTS", "1");
    let rv = Rustviz::new_with_local_plugin(src, cmd)?;
    check_fact_errors(rv.facts())?;
    Ok(rv)
}
