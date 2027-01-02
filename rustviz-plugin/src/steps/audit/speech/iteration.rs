//! A reference can occur on several lines. Read every date, once,
//! including the difference between joint uses and alternatives.
use super::*;
use crate::steps::words::{FutureUse, UseTime};

impl Reader<'_> {
    pub(super) fn later_uses(&mut self, uses: &[FutureUse]) -> Result<()> {
        ensure!(!uses.is_empty(), "no later use");
        let mut names = Vec::new();
        let mut inputs = Vec::new();
        let mut any_required = false;
        for u in uses {
            match u {
                FutureUse::Input(name) => inputs.push(name),
                FutureUse::Read {
                    holder, certain, ..
                } => {
                    any_required |= *certain;
                    if !names.contains(&holder) {
                        names.push(holder);
                    }
                }
            }
        }
        let size = names.len() + inputs.len();
        let sep = if inputs.is_empty() && !any_required {
            " or"
        } else {
            " and"
        };
        for (i, name) in inputs.iter().chain(&names).enumerate() {
            if i > 0 {
                if size > 2 {
                    self.take(",")?;
                }
                if i + 1 == size {
                    self.take(sep)?;
                }
                self.take(" ")?;
            }
            if i < inputs.len() {
                self.take("The borrow must last as long as the input ")?;
                self.take(name)?;
                continue;
            }
            self.take(name)?;
            let mut stated = false;
            for required in [true, false] {
                let mut dates = vec![];
                for u in uses {
                    let FutureUse::Read {
                        holder,
                        line,
                        when,
                        certain,
                    } = u
                    else {
                        continue;
                    };
                    if holder != *name || *certain != required {
                        continue;
                    }
                    let part = match when {
                        UseTime::NextBody => "in the next iteration",
                        UseTime::NextTest => "at the next test",
                        UseTime::AfterLoop => "after the loop",
                        UseTime::Direct => bail!("current use at the next visit"),
                    };
                    let date = format!("on L{line} {part}");
                    if !dates.contains(&date) {
                        dates.push(date);
                    }
                }
                if dates.is_empty() {
                    continue;
                }
                if stated {
                    self.take(" and")?;
                }
                if required {
                    self.take(" is used ")?;
                    self.list(&dates)?;
                } else {
                    self.take(" may be used ")?;
                    self.alternatives(&dates)?;
                }
                stated = true;
            }
            ensure!(stated, "missing use for {name}");
        }
        Ok(())
    }
}
