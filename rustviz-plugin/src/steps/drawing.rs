//! A failed operation can return its owner and diagnostic, never its
//! partly changed rows, grid, links or ink. See steps/19-errors.md.
use super::{Decision, File, Record};
use anyhow::{bail, ensure, Context, Result};
use std::{
    fmt::{self, Write},
    panic::{catch_unwind, Location, UnwindSafe},
};

// Only a call to one() can supply this context. In particular an
// error in a wrapper, the inventory or the source has no such owner.
#[derive(Debug)]
struct Failed {
    owner: u32,
    detail: String,
}

impl fmt::Display for Failed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "body {} at {}", self.owner, self.detail)
    }
}

impl std::error::Error for Failed {}

#[track_caller]
pub(super) fn one<T>(owner: u32, work: impl FnOnce() -> Result<T> + UnwindSafe) -> Result<T> {
    let detail = match catch_unwind(work) {
        Ok(Ok(value)) => return Ok(value),
        Ok(Err(error)) => crate::one_line(&format!(
            "{}: {error:#}",
            crate::location(Location::caller())
        )),
        Err(panic) => crate::panic_detail(&*panic),
    };
    Err(Failed { owner, detail }.into())
}

#[derive(Default)]
pub(super) struct Diagnostics {
    strict: bool,
    snippet: bool,
    pub text: String,
}

impl Diagnostics {
    pub fn for_command(snippet: bool) -> Self {
        Self {
            strict: std::env::var_os("RUSTVIZ_STRICT").is_some_and(|v| v == "1"),
            snippet,
            text: String::new(),
        }
    }
}

// The census has succeeded. Each subsequent attempt borrows the
// records immutably and starts before *both* page limits.
pub(super) fn recover(
    file: &File,
    records: &mut [Record],
    diagnostics: &mut Diagnostics,
    attempt: impl Fn(&[Record]) -> Result<String>,
) -> Result<String> {
    loop {
        let error = match attempt(records) {
            Ok(page) => return Ok(page),
            Err(error) => error,
        };
        let Some(failure) = error.downcast_ref::<Failed>() else {
            return Err(error);
        };
        let r = records
            .iter_mut()
            .find(|r| r.owner == failure.owner)
            .context("unknown failed drawing")?;
        ensure!(
            r.decision == Decision::Inside
                && matches!(r.proof, Some(Ok(_)))
                && !file.author.owners.contains_key(&r.owner),
            "no such drawing to omit: {error:#}"
        );
        // Snippet hosts know the real filename and fence offset.
        let source = if diagnostics.snippet {
            "snippet".into()
        } else {
            file.path
                .as_deref()
                .map_or_else(|| "source".into(), |p| p.display().to_string())
        };
        let row = r.heading.first;
        let detail = &failure.detail;
        if diagnostics.strict {
            // The ordinary page failure carries the unsupported prefix
            // and the same location convention as a fatal plugin panic.
            bail!(
                "internal error at {detail} in {} ({source}:{row}, RUSTVIZ_STRICT=1)",
                r.name
            );
        }
        writeln!(
            diagnostics.text,
            "rustviz: {source}:{row}: couldn't draw {} (internal error at {detail}).",
            r.name
        )?;
        r.decision = Decision::InternalError;
    }
}
