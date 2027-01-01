//! One Cargo invocation can run a driver per target. Wait for all of
//! them before printing or exporting anything. Only a target which
//! actually loaded the requested file can answer.
use super::{inputs::Identity, File};
use crate::{RVPlugin, RVPluginArgs};
use rustc_middle::ty::TyCtxt;
use rustc_session::config::CrateType;
use std::{
    cell::OnceCell,
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};
use tempfile::{NamedTempFile, TempDir};

pub(crate) struct Request {
    dir: TempDir,
    file: Option<String>,
    write: bool,
}

pub fn cli() -> ExitCode {
    let stage = OnceCell::new();
    let code = rustc_plugin::cli_main(RVPlugin {
        stage: Some(&stage),
    });
    if code != ExitCode::SUCCESS {
        return code;
    }
    let Some(request) = stage.into_inner() else {
        return code;
    };
    match request.finish() {
        Ok(()) => code,
        Err(e) => {
            eprintln!("rustviz: {e}");
            ExitCode::FAILURE
        }
    }
}

fn unavailable(file: &str) -> io::Error {
    io::Error::new(io::ErrorKind::NotFound, format!("{file} isn't compiled as part of this crate (check its `mod` declaration). The requested source file is unavailable."))
}

// One target can load both the requested module and its crate root.
// The selected identity must be the one the caller asked for.
fn check_file(requested: &str, selected: Option<&Identity>) -> io::Result<()> {
    let expected = Identity::of(Path::new(requested))?;
    if selected != Some(&expected) {
        return Err(io::Error::other(format!(
            "the compiler selected a different source file than {requested}"
        )));
    }
    Ok(())
}

pub(crate) fn prepare(args: &mut RVPluginArgs, cell: &OnceCell<Request>) -> io::Result<()> {
    let request = Request {
        dir: tempfile::tempdir()?,
        file: args.file.clone(),
        write: args.write_to_cwd,
    };
    if let Some(path) = &mut args.file {
        *path = fs::canonicalize(&path)
            .map_err(|e| {
                if e.kind() == io::ErrorKind::NotFound {
                    unavailable(path)
                } else {
                    io::Error::new(e.kind(), format!("{path}: {e}"))
                }
            })?
            .into_os_string()
            .into_string()
            .map_err(|_| io::Error::other("expected a UTF-8 file path"))?;
    }
    args.stage = Some(request.dir.path().to_owned());
    cell.set(request)
        .map_err(|_| io::Error::other("duplicate request"))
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

pub(super) fn write(
    tcx: TyCtxt<'_>,
    args: &RVPluginArgs,
    file: &File,
    text: String,
) -> io::Result<()> {
    let source = file.path.as_deref();
    let save = if args.write_to_cwd {
        let path =
            source.ok_or_else(|| io::Error::other("the selected source has no local path"))?;
        Some(env::current_dir()?.join(path))
    } else {
        None
    };
    // Standalone hosts know the author's actual filename. For
    // Cargo, stage diagnostics with the one target that may answer.
    let mut warnings = String::new();
    if !args.snippet && text.starts_with('{') && !file.author.ends.is_empty() {
        #[derive(serde::Deserialize)]
        struct Feedback {
            #[serde(default)]
            author_warnings: Vec<(usize, String)>,
        }
        let name = source.map_or_else(|| "source".into(), |p| p.display().to_string());
        for (row, why) in serde_json::from_str::<Feedback>(&text)?.author_warnings {
            warnings.push_str(&format!("rustviz: {name}:{row}: {why}\n"));
        }
    }
    let Some(dir) = &args.stage else {
        if let Some(path) = args.file.as_deref() {
            check_file(path, file.identity.as_ref())?;
        }
        eprint!("{warnings}");
        return deliver(&text, save.as_deref());
    };
    let rank = if tcx.crate_types().contains(&CrateType::Executable) {
        if !args.snippet && env::var_os("CARGO_BIN_NAME").is_none() {
            return Ok(()); // build script
        }
        "bin"
    } else {
        "lib"
    };
    let path = dir.join(format!("{rank}-{}", std::process::id()));
    fs::create_dir(&path)?;
    fs::write(path.join("result"), text)?;
    fs::write(path.join("warnings"), warnings)?;
    if !args.snippet {
        // The library root can be an input of a binary as well.
        fs::write(
            path.join("inputs"),
            serde_json::to_vec(&(&file.identity, &file.inputs))?,
        )?;
    }
    if let Some(name) = save {
        fs::write(path.join("source"), serde_json::to_vec(&name)?)?;
    }
    Ok(())
}

impl Request {
    fn select(&self) -> io::Result<PathBuf> {
        let files = fs::read_dir(self.dir.path())?.collect::<io::Result<Vec<_>>>()?;
        for prefix in ["lib-", "bin-"] {
            let mut matching = files
                .iter()
                .filter(|f| f.file_name().to_string_lossy().starts_with(prefix));
            if let Some(file) = matching.next() {
                let ambiguous = || {
                    io::Error::other("multiple targets match, use --file with a unique source file")
                };
                if matching.next().is_some() || (self.file.is_some() && files.len() > 1) {
                    return Err(ambiguous());
                }
                let inputs = |dir: &Path| -> io::Result<(Option<Identity>, Vec<Identity>)> {
                    Ok(serde_json::from_slice(&fs::read(dir.join("inputs"))?)?)
                };
                if let Some(requested) = self.file.as_deref() {
                    check_file(requested, inputs(&file.path())?.0.as_ref())?;
                } else if files.len() > 1 {
                    let chosen = inputs(&file.path())?.0.ok_or_else(ambiguous)?;
                    for other in &files {
                        if other.path() != file.path() && inputs(&other.path())?.1.contains(&chosen)
                        {
                            return Err(ambiguous());
                        }
                    }
                }
                return Ok(file.path());
            }
        }
        Err(self.file.as_deref().map_or_else(
            || io::Error::other("the requested source file is unavailable in the workspace"),
            unavailable,
        ))
    }

    fn finish(&self) -> io::Result<()> {
        let path = self.select()?;
        let source = if self.write {
            Some(serde_json::from_slice::<PathBuf>(&fs::read(
                path.join("source"),
            )?)?)
        } else {
            None
        };
        eprint!("{}", fs::read_to_string(path.join("warnings"))?);
        deliver(&fs::read_to_string(path.join("result"))?, source.as_deref())
    }
}

#[derive(serde::Deserialize)]
struct Export {
    code_panel: String,
    timeline_panel: String,
    #[serde(default)]
    notes: Vec<String>,
}

fn deliver(text: &str, source: Option<&Path>) -> io::Result<()> {
    let Some(source) = source else {
        return writeln!(io::stdout().lock(), "{text}");
    };
    let page: Export = serde_json::from_str(text)?;
    let folder = source
        .parent()
        .ok_or_else(|| io::Error::other("no parent directory"))?;
    let mut outputs = Vec::new();
    for (name, svg) in [
        ("vis_code.svg", page.code_panel),
        ("vis_timeline.svg", page.timeline_panel),
    ] {
        let mut tmp = NamedTempFile::new_in(folder)?;
        tmp.write_all(svg.as_bytes())?;
        outputs.push((tmp, folder.join(name)));
    }
    for (tmp, path) in outputs {
        tmp.persist(path).map_err(|e| e.error)?;
    }
    for note in page.notes {
        eprintln!("{note}");
    }
    Ok(())
}

#[test]
fn one_reply_must_still_identify_the_requested_file() {
    let lesson = tempfile::tempdir().unwrap();
    let module = lesson.path().join("tickets.rs");
    let root = lesson.path().join("lib.rs");
    fs::write(&module, "pub fn read() {}").unwrap();
    fs::write(&root, "mod tickets;").unwrap();
    let request = Request {
        dir: tempfile::tempdir().unwrap(),
        file: Some(module.to_str().unwrap().to_owned()),
        write: false,
    };
    let target = request.dir.path().join("lib-1");
    fs::create_dir(&target).unwrap();
    let inputs = [Identity::of(&root).unwrap(), Identity::of(&module).unwrap()];
    let answer = |selected: &Identity| {
        let record = serde_json::to_vec(&(Some(selected), &inputs)).unwrap();
        fs::write(target.join("inputs"), record).unwrap();
        request.select()
    };
    assert!(answer(&inputs[0])
        .unwrap_err()
        .to_string()
        .contains("different source file"));
    assert_eq!(answer(&inputs[1]).unwrap(), target);
}
