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
mod project;
mod svg;

pub(super) struct Page<'a> {
    pub code_panel: String,
    pub timeline_panel: String,
    // Bytes written for each nonempty body, before JSON quoting.
    pub group_bytes: Vec<(usize, u32)>,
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notice_site: Option<Site>,
}

// Disjoint blocks can declare functions with the same printed
// path. Include the other visible declarations even when their
// drawings have no notice. A skip leaves its heading in the text.
struct Headings<'a> {
    names: BTreeMap<&'a str, usize>,
    rows: BTreeMap<(&'a str, usize), usize>,
}

impl<'a> Headings<'a> {
    fn new(records: &'a [Record]) -> Self {
        let mut titles = Self {
            names: BTreeMap::new(),
            rows: BTreeMap::new(),
        };
        for r in records {
            *titles.names.entry(&r.name).or_default() += 1;
            *titles.rows.entry((&r.name, r.heading.first)).or_default() += 1;
        }
        titles
    }

    fn name(&self, file: &File, r: &Record) -> String {
        let name = r.name.as_str();
        if self.names[name] == 1 {
            return name.to_owned();
        }
        let row = r.heading.first;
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
    offer(file, records, &BTreeMap::new()).unwrap()
}

pub(super) fn offer<'a>(
    file: &File,
    records: &'a [Record],
    limits: &BTreeMap<u32, Decision>,
) -> anyhow::Result<Page<'a>> {
    let headings = Headings::new(records);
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
            Decision::TooLarge {
                dimension: "loop", ..
            } => Some(Notice::LoopLimit),
            Decision::TooLarge { .. } => Some(Notice::TooLong),
            Decision::Unchecked => Some(Notice::Unchecked),
            Decision::Inside => match (
                &r.written,
                r.values.as_ref().and_then(|v| v.as_ref().ok()),
                &r.proof,
            ) {
                (Ok(f), Some(h), Some(Ok(_))) => {
                    // Step 88 checkpoint. Keep the analysis available to checked
                    // until the page can account for the dates of the item and next.
                    if f.iteration.as_ref().is_some_and(|s| s.items.is_some()) {
                        anyhow::bail!("the drawing for a for loop is unfinished");
                    }
                    let table = branch::Table::for_paths(file, f, h)?;
                    let mut products = table.mounts(f);
                    let body = match h.single() {
                        Some(path) => {
                            let mut b = describe::body(
                                file,
                                r.owner,
                                r.heading,
                                f,
                                path,
                                &branch::Plan::new(file, f, h),
                                products.pop().unwrap(),
                            );
                            branch::extensions(file, f, path, &mut b);
                            if let Some(mut request) = project::Request::new(file, f, &b) {
                                request.observe(path, &b);
                                request.apply(&mut b);
                            }
                            b
                        }
                        None => branch::describe(file, r.owner, r.heading, f, h, products, &table)?,
                    };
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
                .push(headings.name(file, r));
        }
        inventory.push(Entry {
            owner: r.owner,
            name: &r.name,
            heading: r.heading,
            decision,
            drawn: matches!(decision, Decision::Inside) && notice.is_none(),
            notice,
            notice_site: if decision == Decision::Outside {
                r.obstacle.map(|o| o.site)
            } else {
                None
            },
        });
    }
    let notes = groups
        .into_iter()
        .map(|(reason, names)| reason.say(&names))
        .collect();
    let scene = layout::place(file, bodies);
    let (code_panel, timeline_panel, group_bytes) = svg::draw(file, &scene);
    Ok(Page {
        code_panel,
        timeline_panel,
        group_bytes,
        height: scene.height,
        notes,
        inventory,
    })
}
