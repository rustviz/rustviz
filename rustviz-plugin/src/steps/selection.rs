//! One Cargo invocation can run a driver per target. Wait for all of
//! them before printing anything. Only a target that actually loaded
//! the requested file can answer, irrespective of its module name.
use crate::{RVPlugin, RVPluginArgs};
use rustc_middle::ty::TyCtxt;
use rustc_session::config::CrateType;
use std::{cell::OnceCell, env, fs, io, path::Path, process::ExitCode};
use tempfile::TempDir;

pub fn cli() -> ExitCode {
    let stage = OnceCell::new();
    let code = rustc_plugin::cli_main(RVPlugin {
        stage: Some(&stage),
    });
    if code != ExitCode::SUCCESS {
        return code;
    }
    let Some(dir) = stage.into_inner() else {
        return code;
    };
    match select(dir.path()) {
        Ok(text) => {
            println!("{text}");
            code
        }
        Err(e) => {
            eprintln!("rustviz: {e}");
            ExitCode::FAILURE
        }
    }
}

pub(crate) fn prepare(args: &mut RVPluginArgs, cell: &OnceCell<TempDir>) -> io::Result<()> {
    if let Some(path) = &mut args.file {
        *path = fs::canonicalize(&path)
            .map_err(|e| io::Error::new(e.kind(), format!("{path}: {e}")))?
            .into_os_string()
            .into_string()
            .map_err(|_| io::Error::other("expected a UTF-8 file path"))?;
    }
    let dir = tempfile::tempdir()?;
    args.stage = Some(dir.path().to_owned());
    cell.set(dir)
        .map_err(|_| io::Error::other("duplicate lesson request"))
}

// Ask Cargo to rerun the driver even on an identical second request.
// PLUGIN_ARGS includes the fresh directory for this invocation.
pub(crate) fn track(config: &mut rustc_interface::Config) {
    use rustc_span::Symbol;
    config.track_state = Some(Box::new(|sess| {
        let value = env::var("PLUGIN_ARGS").ok().map(|v| Symbol::intern(&v));
        sess.env_depinfo
            .borrow_mut()
            .insert((Symbol::intern("PLUGIN_ARGS"), value));
    }));
}

pub(super) fn write(tcx: TyCtxt<'_>, dir: &Path, text: String) -> io::Result<()> {
    let rank = if tcx.crate_types().contains(&CrateType::Executable) {
        if env::var_os("CARGO_BIN_NAME").is_none() {
            return Ok(()); // build script
        }
        "bin"
    } else {
        "lib"
    };
    let path = dir.join(format!("{rank}-{}", std::process::id()));
    use std::io::Write;
    fs::File::create_new(path)?.write_all(text.as_bytes())
}

fn select(dir: &Path) -> io::Result<String> {
    let files = fs::read_dir(dir)?.collect::<io::Result<Vec<_>>>()?;
    for prefix in ["lib-", "bin-"] {
        let mut matching = files
            .iter()
            .filter(|f| f.file_name().to_string_lossy().starts_with(prefix));
        if let Some(file) = matching.next() {
            if matching.next().is_some() {
                return Err(io::Error::other(
                    "multiple targets match, use --file with a unique source file",
                ));
            }
            return fs::read_to_string(file.path());
        }
    }
    Err(io::Error::other(
        "the requested source file is unavailable in the workspace",
    ))
}
