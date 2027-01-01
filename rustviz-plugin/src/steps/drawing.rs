//! A failed operation can return its owner and diagnostic, never its
//! partly changed rows, grid, links or ink. See steps/19-errors.md.
use super::{Decision, File, Record};
use anyhow::{anyhow, ensure, Context, Result};
use std::{
    fmt::{self, Write},
    panic::{catch_unwind, Location, UnwindSafe},
};

// Only a call to one() can supply this context. In particular an
// error in a wrapper, the inventory or the source has no such owner.
#[derive(Debug)]
struct Failed {
    owner: u32,
    at: &'static Location<'static>,
}

impl fmt::Display for Failed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "body {} at {}", self.owner, self.at)
    }
}

#[track_caller]
pub(super) fn one<T>(owner: u32, work: impl FnOnce() -> Result<T> + UnwindSafe) -> Result<T> {
    let at = Location::caller();
    catch_unwind(work)
        .unwrap_or_else(|panic| Err(anyhow!("panic at {}", crate::panic_detail(&*panic))))
        .context(Failed { owner, at })
}

// The census has succeeded. Each subsequent attempt borrows the
// records immutably and starts before *both* page limits.
pub(super) fn recover(
    file: &File,
    records: &mut [Record],
    diagnostics: &mut String,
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
        let source = file
            .path
            .as_deref()
            .map_or_else(|| "source".into(), |p| p.display().to_string());
        writeln!(
            diagnostics,
            "rustviz: internal error in {} ({source}:{}): {error:#}",
            r.name, r.heading.first
        )?;
        r.decision = Decision::InternalError;
    }
}
