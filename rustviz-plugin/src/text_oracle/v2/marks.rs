//! Space for verified changes and calls with no appropriate hit target.
//! Layout consumes sealed facts. Each added mark has a compiler body,
//! occurrence, subject and role before geometry is assigned. Only the
//! layout step sees the conversion to expanded panel coordinates.
use super::replay::escape;
use super::*;
use std::fmt::Write;
pub(crate) type Rows = BTreeMap<usize, (usize, i64)>;
pub(super) struct Extra<'a> {
    pub rows: &'a Rows,
    pub first: usize,
    pub timeline: bool,
    items: Vec<Item>,
    slots: BTreeMap<(u32, usize, Location, String, String), usize>,
}
struct Item {
    body: u32,
    at: Location,
    label: String,
    line: usize,
    y: i64,
    role: &'static str,
    event: &'static str,
}
impl<'a> Extra<'a> {
    pub fn new(rows: &'a Rows, first: usize, panel: &str) -> Self {
        Self {
            rows,
            first,
            timeline: panel == "timeline",
            items: vec![],
            slots: BTreeMap::new(),
        }
    }
    pub fn reserve(
        &mut self,
        body: u32,
        at: Location,
        row: usize,
        role: &'static str,
        event: &'static str,
        label: String,
    ) -> Option<usize> {
        if !self.timeline {
            return None;
        }
        let &(line, y) = self.rows.get(&row)?;
        let key = (body, row, at, role.to_owned(), label.clone());
        let node = *self.slots.entry(key).or_insert_with(|| {
            let i = self.first + self.items.len();
            self.items.push(Item {
                body,
                at,
                label,
                line,
                y,
                role,
                event,
            });
            i
        });
        Some(node)
    }
    pub fn empty(&self) -> bool {
        self.items.is_empty()
    }
    pub fn layout(
        self,
        xml: &str,
        doc: &roxmltree::Document<'_>,
        proofs: &mut [verify::Proven],
    ) -> Result<String, &'static str> {
        let root = doc.root_element();
        let width = root.attribute_node("width").ok_or("missing panel width")?;
        let start = width
            .value()
            .trim_end_matches("px")
            .parse::<i64>()
            .map_err(|_| "bad panel width")?;
        let mut furthest = start;
        let mut positions = BTreeMap::new();
        let mut new = String::new();
        let mut next = self.first;
        let mut indices = BTreeMap::new();
        for p in proofs.iter_mut().filter(|p| p.node() >= self.first) {
            let node = p.node();
            let item = &self.items[node - self.first];
            let Item {
                body,
                at,
                label,
                line,
                y,
                role,
                event,
            } = item;
            if p.domain().body.def_index() != *body
                || !p.context().iter().any(|c| match c {
                    Cut::OnEdge(from, _) => from == at,
                    _ => c.at() == *at,
                })
            {
                return Err("added mark outside occurrence");
            }
            let index=*indices.entry(node).or_insert_with(||{
                let x=positions.entry(*y).or_insert(start+14);
                let key=format!("extra-{body}-{}-{}-{next}",at.block.as_u32(),at.statement_index);
                let event=escape(event);
                let title=escape(label);
                let id=format!("{title}@L{line}:{role}:{event}#{key}");
                if *role=="fn"{
                    writeln!(new,r#"<text x="{x}" y="{y}" class="functionLogo tooltip-trigger fn-trigger" stroke="var(--rv-code)" data-tooltip-text="" data-rv-id="{id}" data-rv-kind="{role}" data-rv-event="{event}" data-rv-var="{title}" data-rv-line="{line}" data-underline="none">f</text>"#).unwrap();
                    *x+=26;
                }else if *role=="arrow"{
                    writeln!(new,r#"<text x="{x}" y="{y}" class="label tooltip-trigger" fill="var(--rv-code)" data-tooltip-text="" data-rv-id="{id}" data-rv-kind="arrow" data-rv-event="{event}" data-rv-var="{title}" data-rv-line="{line}" data-underline="none">{title}</text>"#).unwrap();
                    *x+=24+13*label.chars().count() as i64;
                }else{
                    writeln!(new,r#"<text x="{x}" y="{y}" class="label tooltip-trigger" fill="var(--rv-code)" data-tooltip-text="" data-rv-id="{id}" data-rv-kind="{role}" data-rv-event="{event}" data-rv-var="{title}" data-rv-line="{line}" data-underline="none">● {title}</text>"#).unwrap();
                    *x+=34+13*label.chars().count() as i64;
                }
                furthest=furthest.max(*x);
                next+=1;
                next-1
            });
            p.placed(index);
        }
        let mut extended = xml.to_owned();
        let end = xml.rfind("</svg>").ok_or("missing panel end")?;
        extended.insert_str(end, &new);
        extended.replace_range(width.range_value(), &format!("{furthest}px"));
        Ok(extended)
    }
}
