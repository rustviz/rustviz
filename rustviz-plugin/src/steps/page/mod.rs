//! Project a checked history onto a pair of linked, aligned panels.
//! Classification owns the inventory. A mark cannot add an owner.
use super::words::Notice;
use super::{
    file::{File, Site},
    history::{self, History, Id},
    written::{Function, Slot},
    Decision, Kind, Record,
};
use serde::Serialize;
use std::collections::BTreeMap;

mod branch;
mod describe;
mod layout;
mod model;
mod parts;
mod svg;

pub(super) struct Page<'a> {
    pub code_panel: String,
    pub timeline_panel: String,
    pub height: usize,
    pub notes: Vec<String>,
    pub inventory: Vec<Entry<'a>>,
}

#[derive(Serialize)]
pub(super) struct Entry<'a> {
    pub owner: u32,
    pub name: &'a str,
    pub heading: Site,
    #[serde(flatten)]
    pub decision: &'a Decision,
    pub drawn: bool,
    pub notice: Option<Notice>,
}

// All geometry uses physical rows. Convert dates to the consecutive
// numbers the reader sees only at the point of composing an answer.
struct Lines(Vec<usize>);

impl Lines {
    fn new(file: &File) -> Self {
        let mut n = 0;
        let mut rows = vec![0];
        for i in 1..=file.lines.len() {
            if file.hidden.contains(&i) {
                rows.push(0);
            } else {
                n += 1;
                rows.push(n);
            }
        }
        Self(rows)
    }

    fn number(&self, line: usize) -> usize {
        self.0[line]
    }
}

pub(super) fn render<'a>(file: &File, records: &'a [Record]) -> Page<'a> {
    let lines = Lines::new(file);
    let mut bodies = Vec::new();
    let mut inventory = Vec::new();
    let mut groups: BTreeMap<Notice, Vec<String>> = BTreeMap::new();
    let mut counts = BTreeMap::<_, usize>::new();
    for r in records {
        *counts.entry(r.heading.start).or_default() += 1;
    }
    for r in records {
        let notice = match &r.decision {
            Decision::Author { .. } => None,
            Decision::Outside => Some(r.outside_notice()),
            Decision::Crowded { .. } => Some(Notice::Crowded),
            Decision::TooLarge { .. } => Some(Notice::TooLong),
            Decision::Unchecked => Some(Notice::Unchecked),
            Decision::Inside => {
                let draft = match &r.lesson {
                    super::Lesson::Whole(w) => match (&w.written, &w.values, &w.proof) {
                        (Ok(f), Some(Ok(h)), Some(Ok(_))) => Some(match h.single() {
                            Some(path) => describe::body(file, &lines, r.owner, r.heading, f, path),
                            None => branch::describe(file, &lines, r.owner, r.heading, f, h),
                        }),
                        _ => None,
                    },
                    super::Lesson::Parts(p) => match (&p.values, &p.proof) {
                        (Some(Ok(h)), Some(Ok(_))) => {
                            Some(parts::body(&lines, r.owner, r.heading, &p.written, h))
                        }
                        _ => None,
                    },
                };
                if let Some(mut body) = draft {
                    if counts[&r.heading.start] > 1 {
                        body.instance = Some(r.name.clone());
                    }
                    bodies.push(body);
                    None
                } else {
                    Some(Notice::Unchecked)
                }
            }
        };
        if let Some(reason) = notice {
            groups.entry(reason).or_default().push(r.name.clone());
        }
        inventory.push(Entry {
            owner: r.owner,
            name: &r.name,
            heading: r.heading,
            decision: &r.decision,
            drawn: matches!(r.decision, Decision::Inside) && notice.is_none(),
            notice,
        });
    }
    let notes = groups
        .into_iter()
        .map(|(reason, names)| reason.say(&names))
        .collect();
    let scene = layout::place(&lines, bodies);
    let (code_panel, timeline_panel) = svg::draw(file, &lines, &scene);
    Page {
        code_panel,
        timeline_panel,
        height: scene.height,
        notes,
        inventory,
    }
}
