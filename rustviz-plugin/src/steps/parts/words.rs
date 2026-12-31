//! The first product lesson. A permission carries four independent
//! verdicts. A close carries the entire sequence in destruction order.
use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Part {
    BeforeBrace,
    Title {
        name: String,
        ty: String,
    },
    Incoming {
        name: String,
        ty: String,
    },
    Move {
        path: String,
        into: String,
    },
    Borrow {
        path: String,
        into: String,
    },
    Copy {
        from: String,
        into: String,
    },
    Release {
        path: String,
        holder: String,
        still: bool,
    },
    Remainder {
        owner: String,
        losses: Vec<(String, usize)>,
        present: Vec<String>,
    },
    Keeps {
        name: String,
        path: String,
        used: usize,
        end: usize,
    },
    Needs {
        path: String,
        row: usize,
        borrowed: bool,
    },
    Pointer {
        name: String,
        path: String,
        lost: Option<usize>,
    },
    Fixed(String),
    Edits {
        name: String,
        read: bool,
        exclusive: bool,
        take: bool,
        assign: bool,
        copy: bool,
    },
    Close {
        name: String,
        drops: Vec<String>,
        losses: Vec<(String, usize)>,
    },
}

fn join(xs: &[String], word: &str) -> String {
    match xs {
        [] => String::new(),
        [one] => one.clone(),
        [a, b] => format!("{a} {word} {b}"),
        [head @ .., end] => format!("{}, {word} {end}", head.join(", ")),
    }
}

impl Part {
    pub fn arrow_label(&self) -> Option<&str> {
        match self {
            Self::Move { path, .. } | Self::Borrow { path, .. } | Self::Release { path, .. } => {
                Some(path)
            }
            _ => None,
        }
    }
    pub fn say(&self) -> String {
        use Part::*;
        match self {
            BeforeBrace => "Try one edit just before this closing brace.".into(),
            Title { name, ty } => format!("{name} has type {ty}."),
            Incoming { name, ty } => format!("The caller moves a value of type {ty} into {name}."),
            Move { path, into } => format!("{path} moves into {into}."),
            Borrow { path, into } => format!("{into} borrows {path} immutably."),
            Copy { from, into } => format!("{from} is copied into {into}."),
            Release {
                path,
                holder,
                still,
            } => {
                let more = if *still {
                    format!(" Another borrow of {path} is still in use.")
                } else {
                    String::new()
                };
                format!("{holder} isn’t used again, so this immutable borrow of {path} ends here.{more}")
            }
            Remainder {
                owner,
                losses,
                present,
            } => {
                let moved = losses
                    .iter()
                    .map(|(x, l)| format!("{x} moved on L{l}"))
                    .collect::<Vec<_>>();
                let mut s = format!(
                    "{}, so you can’t move or borrow {owner} as a whole.",
                    join(&moved, "and")
                );
                if !present.is_empty() {
                    let verb = if present.len() == 1 { "is" } else { "are" };
                    s.push_str(&format!(
                        " {} {verb} still in {owner}.",
                        join(present, "and")
                    ));
                }
                s
            }
            Keeps {
                name,
                path,
                used,
                end,
            } => format!(
                "The copy of {name} on L{used} needs this borrow of {path}. It ends on L{end}."
            ),
            Needs {
                path,
                row,
                borrowed,
            } => {
                let action = if *borrowed { "borrows" } else { "moves" };
                format!("L{row} {action} {path}.")
            }
            Pointer {
                name,
                path,
                lost: Some(row),
            } => format!("{path} moved on L{row}, so you can’t use {name}."),
            Pointer {
                name,
                path,
                lost: None,
            } => format!("{name} is an immutable reference to {path}."),
            Fixed(name) => format!("{name} isn’t declared with mut."),
            Edits {
                name,
                read,
                exclusive,
                take,
                assign,
                copy,
            } => {
                let mut sentences = vec![];
                for (ok, intro, conjunction) in
                    [(true, "You can", "and"), (false, "You can’t", "or")]
                {
                    let mut actions = vec![];
                    if *read == ok && *exclusive == ok {
                        actions.push(format!("borrow {name} immutably or mutably"));
                    } else if *read == ok {
                        actions.push(format!("borrow {name} immutably"));
                    } else if *exclusive == ok {
                        actions.push(format!("borrow {name} mutably"));
                    }
                    if *take == ok {
                        let verb = if *copy { "copy" } else { "move" };
                        actions.push(format!(
                            "{verb} {}",
                            if actions.is_empty() { name } else { "it" }
                        ));
                    }
                    if *assign == ok {
                        actions.push(format!(
                            "assign to {}",
                            if actions.is_empty() { name } else { "it" }
                        ));
                    }
                    if !actions.is_empty() {
                        sentences.push(format!("{intro} {}.", join(&actions, conjunction)));
                    }
                }
                sentences.join(" ")
            }
            Close {
                name,
                drops,
                losses,
            } => {
                let mut s = format!("{name} goes out of scope.");
                for x in drops {
                    if x == name {
                        s.push_str(" Its String is dropped here.");
                    } else {
                        s.push_str(&format!(" {x} is dropped here."));
                    }
                }
                for (field, row) in losses {
                    s.push_str(&format!(" {field} moved on L{row}."));
                }
                s
            }
        }
    }
}
