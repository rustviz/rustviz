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

mod describe;
mod layout;
mod model;
mod project;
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
    pub decision: Decision,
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
            if file.author.hidden.contains(&i) {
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

// Disjoint blocks can declare functions with the same printed
// path. Include the other visible declarations even when their
// drawings have no notice. A skip leaves its heading in the text.
struct Headings<'a> {
    names: BTreeMap<&'a str, usize>,
    rows: BTreeMap<(&'a str, usize), usize>,
}

impl<'a> Headings<'a> {
    fn new(lines: &Lines, records: &'a [Record]) -> Self {
        let mut titles = Self {
            names: BTreeMap::new(),
            rows: BTreeMap::new(),
        };
        for r in records {
            let row = lines.number(r.heading.first);
            if row > 0 {
                *titles.names.entry(&r.name).or_default() += 1;
                *titles.rows.entry((&r.name, row)).or_default() += 1;
            }
        }
        titles
    }

    fn name(&self, file: &File, lines: &Lines, r: &Record) -> String {
        let name = r.name.as_str();
        if self.names[name] == 1 {
            return name.to_owned();
        }
        let row = lines.number(r.heading.first);
        if self.rows[&(name, row)] == 1 {
            return format!("{name} (L{row})");
        }
        let start = file.lines[r.heading.first - 1];
        let col = file.text[start..r.heading.start].encode_utf16().count() + 1;
        format!("{name} (L{row}, C{col})")
    }
}

#[cfg(test)]
pub(super) fn render<'a>(file: &File, records: &'a [Record]) -> Page<'a> {
    offer(file, records, &BTreeMap::new())
}

pub(super) fn offer<'a>(
    file: &File,
    records: &'a [Record],
    limits: &BTreeMap<u32, Decision>,
) -> Page<'a> {
    let lines = Lines::new(file);
    let headings = Headings::new(&lines, records);
    let mut bodies = Vec::new();
    let mut inventory = Vec::new();
    let mut groups: BTreeMap<Notice, Vec<String>> = BTreeMap::new();
    for r in records {
        let decision = file
            .author
            .owners
            .get(&r.owner)
            .or_else(|| limits.get(&r.owner))
            .copied()
            .unwrap_or(r.decision);
        let notice = match decision {
            Decision::Author { .. } => None,
            Decision::Outside => Some(r.outside_notice()),
            Decision::Crowded { .. } => Some(Notice::Crowded),
            Decision::TooLarge {
                dimension: "page" | "marks",
                ..
            } => Some(Notice::PageLimit),
            Decision::TooLarge { .. } => Some(Notice::TooLong),
            Decision::Unchecked => Some(Notice::Unchecked),
            Decision::Inside => match (
                &r.written,
                r.values
                    .as_ref()
                    .and_then(|v| v.as_ref().ok())
                    .and_then(|p| p.single()),
                &r.proof,
            ) {
                (Ok(f), Some(h), Some(Ok(_))) => {
                    let mut body = describe::body(file, &lines, r.owner, r.heading, f, h);
                    project::excerpt(file, f, h, &mut body);
                    bodies.push(body);
                    None
                }
                _ => Some(Notice::Unchecked),
            },
        };
        if let Some(reason) = notice {
            groups
                .entry(reason)
                .or_default()
                .push(headings.name(file, &lines, r));
        }
        inventory.push(Entry {
            owner: r.owner,
            name: &r.name,
            heading: r.heading,
            decision,
            drawn: matches!(decision, Decision::Inside) && notice.is_none(),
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
