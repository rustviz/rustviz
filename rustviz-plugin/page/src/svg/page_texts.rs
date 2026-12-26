//! Resolve the drawing's element ids against their typed captions.
use super::rv_attrs::Marks;
use super::rv_attrs::MarkKind;
use rustviz_words::Caption;
use std::collections::{BTreeMap, HashMap};

pub(crate) struct Texts { of:Vec<Caption> }
impl Texts {
    pub fn from_marks(marks:&Marks)->Self {
        Self { of:marks.list.iter().map(|m| m.reason.text()).collect() }
    }

    /// For independent checks only. Link each sentence of a mark back
    /// to its contributing (body part, cause) indices. Use the caption
    /// sent to the browser, including omissions and coalesced sentences.
    pub fn steps(&self,marks:&Marks)->BTreeMap<usize,Vec<Vec<(usize,usize)>>> {
        let mut steps=BTreeMap::new();
        for (i,mark) in marks.list.iter().enumerate() {
            if self.of[i].is_empty() && mark.kind!=MarkKind::Dot {continue}
            let mut causes=Vec::new();
            for (p,(_,part)) in mark.reason.parts.iter().enumerate() {
                for reason in part.explained() {
                    let r=part.causes.iter().position(|c|std::ptr::eq(c,reason)).unwrap();
                    causes.push((p,r));
                }
            }
            let index=self.of[i].inputs().map(|s|s.iter().map(|&j|causes[j]).collect()).collect();
            steps.insert(i,index);
        }
        steps
    }

    pub fn claims(&self,marks:&Marks) -> serde_json::Value {
        let map:BTreeMap<_,_>=marks.elements.iter().map(|(id,i)|(id,&self.of[*i])).collect();
        serde_json::to_value(map).unwrap()
    }
}

// Attributes carry HTML inside XML. Only a complete caption reaches the page.
fn hover(out:&mut String, text:&str) {
    out.push_str("data-tooltip-text=\"");
    out.push_str(&super::names::escape_tooltip_name(text).replace('\n',"&#10;"));
    out.push('"');
}

const SLOT: &str = "data-rv-hover=\"";

#[cfg(test)]
fn put(svg: &str, marks: &Marks, texts: &Texts) -> String {
    put_at(svg, marks, texts, None, None)
}

pub(crate) type Bullets = BTreeMap<usize,Vec<Vec<usize>>>;

pub(crate) fn put_at(
    svg: &str, marks: &Marks, texts: &Texts, source: Option<&super::pieces::Written<'_>>,
    mut bullets: Option<&mut Bullets>,
) -> String {
    let of: HashMap<&str, usize> = marks.elements.iter().map(|(id, m)| (id.as_str(), *m)).collect();
    let mut out = String::with_capacity(svg.len() * 2);
    let mut rest = svg;
    while let Some(end) = rest.find('<').and_then(|at| tag_end(&rest[at..]).map(|n| at + n)) {
        let (chunk, after) = rest.split_at(end);
        let (before,tag)=chunk.split_at(chunk.find('<').unwrap());
        out.push_str(before);
        rest = after;
        let value = |name: &str| { let from = tag.find(name)? + name.len(); Some((from, from + tag[from..].find('"')?)) };
        let mark = value("data-rv-id=\"").and_then(|(a, b)| {
            let id = unescape(&tag[a..b]);
            // (A part of a mark: `ID/line`. A name can have a slash too.)
            of.get(id.as_str()).or_else(|| of.get(id.rsplit_once('/')?.0)).copied()
        });
        let Some((from,to))=value(SLOT) else {out.push_str(tag);continue};
        let i=mark.expect("data-rv-id");
        let caption=&texts.of[i];
        let start=&tag[..from-SLOT.len()];
        if caption.is_empty() {
            out.push_str(start.replace("tooltip-trigger", "").replacen(' ', " pointer-events=\"none\" ", 1).trim_end());
        } else {
            out.push_str(start);
            if let Some(written) = source {
                let (text,details) = written.explain(&marks.list[i],caption);
                details.attribute(&mut out);
                if let Some(links)=bullets.as_deref_mut() {
                    if let Some(items)=details.sentences() {links.insert(i,items);}
                }
                hover(&mut out,&text);
            } else {
                hover(&mut out,&caption.words());
            }
        }
        out.push_str(&tag[to+1..]);
    }
    out.push_str(rest);
    out
}

/// The dots and call signs that lie on each other, as indices into `marks.list`:
/// (the dot, the sign).
#[cfg(test)]
pub(crate) fn on_one_spot(svg: &str, marks: &Marks) -> Vec<(usize, usize)> {
    let of: HashMap<&str, usize> = marks.elements.iter().map(|(id, m)| (id.as_str(), *m)).collect();
    let value = |tag: &str, name: &str| { let from = tag.find(name)? + name.len(); Some(tag[from..from + tag[from..].find('"')?].to_owned()) };
    let mut spots: BTreeMap<(String, String), Vec<usize>> = BTreeMap::new();
    // (A dot with the drop's triangle is a group: its circle has the place.)
    let mut group = None;
    let mut rest = svg;
    while let Some(end) = rest.find('<').and_then(|at| tag_end(&rest[at..]).map(|n| at + n)) {
        let tag = &rest[rest.find('<').unwrap_or(0)..end];
        rest = &rest[end..];
        let mark = value(tag, " data-rv-id=\"").and_then(|id| of.get(unescape(&id).as_str()).copied());
        if tag.starts_with("<g ") { group = mark; continue; }
        if tag.starts_with("</g>") { group = None; continue; }
        let at = if tag.starts_with("<circle ") { [" cx=\"", " cy=\""] } else if tag.starts_with("<use ") { [" x=\"", " y=\""] } else { continue };
        let (Some(n), Some(x), Some(y)) = (mark.or(group), value(tag, at[0]), value(tag, at[1])) else { continue };
        if matches!(marks.list[n].kind, MarkKind::Dot | MarkKind::Call) { spots.entry((x, y)).or_default().push(n); }
    }
    let mut both: Vec<_> = spots.into_values().filter_map(|on| match on[..] {
        [a, b] if a != b => match (marks.list[a].kind, marks.list[b].kind) {
            (MarkKind::Dot, MarkKind::Call) => Some((a, b)),
            (MarkKind::Call, MarkKind::Dot) => Some((b, a)),
            _ => None,
        },
        _ => None,
    }).collect();
    both.sort_unstable();
    both
}

/// Behind the `>` that ends a tag: one in an attribute's value (`a>b@L2:arrow`)
/// doesn't, escaped or not.
fn tag_end(tag: &str) -> Option<usize> {
    let mut quote = None;
    for (i, c) in tag.char_indices() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (None, '"' | '\'') => quote = Some(c),
            (None, '>') => return Some(i + 1),
            _ => {}
        }
    }
    None
}

fn unescape(value: &str) -> String {
    value.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&#39;", "'").replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::svg::rv_attrs::Mark;

    #[test]
    fn one_published_item_links_back_to_both_parts_of_a_line() {
        use crate::plan::{self, At, Evidence, Key, Piece, Reason};
        use rustviz_words::{Fact, Panel, Stretch};
        let reason = |i| Reason {
            site: Evidence { spot:crate::plan::Spot::Step,individual:None,supplier:None,copied:None,
                piece:Some(Piece(i,i+1)), entering:false, interval:None, sign:None,
                fact:Key::Line(0,At::Before(i)), at:i, way:None, arms:vec![], row:1, jump:None,
            },
            data:Fact::State(Stretch::Elsewhere),
        };
        let mut mark=Mark::bare(MarkKind::Line {beside:true});
        mark.reason.parts=vec![
            (1,plan::Mark {causes:vec![reason(1),reason(0)],
                omitted:[Key::Line(0,At::Before(1))].into(),..Default::default()}),
            (2,plan::Mark {causes:vec![reason(2)],..Default::default()}),
        ];
        let marks=Marks {list:vec![mark],elements:vec![("path".into(),0)]};
        let texts=Texts::from_marks(&marks);
        let written=super::super::pieces::Written {
            starts:&[0], panel:&Panel::hiding([]),
            code:&crate::code::CodeLines::new(&[(1,"x y".to_string())].into()),
        };
        let mut links=Bullets::new();
        let svg=r#"<path data-rv-hover="" data-rv-id="path"/>"#;
        let out=put_at(svg,&marks,&texts,Some(&written),Some(&mut links));
        assert_eq!(out,put_at(svg,&marks,&texts,Some(&written),None));
        assert!(out.contains("[[[1,0,1]],[[1,2,3]]]"));
        assert_eq!(links[&0], [vec![0]]);
        assert_eq!(texts.steps(&marks)[&0], [vec![(0,1),(1,0)]]);
    }

    #[test]
    fn a_sign_lies_on_the_dot_under_it() {
        let mark = Mark::bare;
        let marks = Marks { list: vec![mark(MarkKind::Dot), mark(MarkKind::Call), mark(MarkKind::Dot), mark(MarkKind::Call)],
            elements: vec![("v@L1:dot".into(), 0), ("v@L1:call".into(), 1), ("w@L1:dot".into(), 2), ("w@L2:call".into(), 3)] };
        let svg = "<g data-rv-id=\"v@L1:dot\"><circle cx=\"70\" cy=\"5\"/></g><circle cx=\"90\" cy=\"5\" data-rv-id=\"w@L1:dot\"/><use data-hash=\"1\" x=\"70\" y=\"5\" data-rv-id=\"v@L1:call\"/><use x=\"90\" y=\"25\" data-rv-id=\"w@L2:call\"/>";
        assert_eq!(on_one_spot(svg, &marks), [(0, 1)]);
    }

    /// (And a mark without one is no trigger.)
    #[test]
    fn a_text_goes_on_its_own_element() {
        let mark = Mark::bare;
        let column = crate::svg::rv_attrs::Column { hash: 1, body: None, places: vec![], label: "v".into() };
        let header = Mark { on: Some(crate::svg::rv_attrs::End::Column(column)), ..mark(MarkKind::Header) };
        let marks = Marks { list: vec![mark(MarkKind::Dot), mark(MarkKind::Arrow), header],
            elements: vec![("v@L1:dot".into(), 0), ("a>b@L2:arrow".into(), 1), ("hdr:v".into(), 2)] };
        let svg = "<g><circle data-rv-hover=\"\" data-rv-id=\"v@L1:dot\"/><g data-rv-hover=\"old\" data-rv-id=\"a&gt;b@L2:arrow\"/><text data-rv-hover=\"v, mutable\" data-rv-id=\"hdr:v\">v</text></g>";
        use rustviz_words::{caption, Fact, State, Stretch, Event, Passage, Located, Method, To};
        let holds=caption([&Fact::<()>::State(Stretch::Here(State::Held {
            what:"v".into(),owns:true,noun:rustviz_words::TypeName::of(rustviz_words::TypeForm::Rust("Vec<u8>".parse().unwrap()))
        }))]);
        let moves=caption([&Fact::Event {what:Event::Transfer(Passage::Give {
            from:Located::new((),"a".into()),to:rustviz_words::Arrival::new((),To::Place("b".into())),method:Method::Move,
        }),when:None,may:rustviz_words::Certainty::Certain}]);
        let none=caption::<()>([]);
        let out = put(svg, &marks, &Texts { of: vec![holds.clone(), none.clone(), none.clone()] });
        let gaps=svg.replace("<g data-", "\n  <g data-");
        let silent=put(&gaps,&marks,&Texts {of:vec![none.clone();3]});
        assert!(silent.contains("\n  <g pointer-events=\"none\" data-"),"{silent}");
        let label=put(&svg.replace("<text ", "<text x=\"10\" class=\"label tooltip-trigger\" "),&marks,&Texts {of:vec![none.clone();3]});
        assert!(label.contains("<text pointer-events=\"none\" x=\"10\""),"{label}");
        assert!(!label.contains("tooltip-trigger") && !label.contains("data-rv-hover"));
        let raw = put(&svg.replace("a&gt;b", "a>b"), &marks, &Texts { of: vec![holds,moves,none] });
        assert!(raw.contains("data-tooltip-text=\"a moves into b.\" data-rv-id=\"a>b@L2:arrow\"") && !raw.contains("old"), "{raw}");
        assert_eq!(out, "<g><circle data-tooltip-text=\"v owns a Vec&amp;lt;u8&amp;gt;.\" data-rv-id=\"v@L1:dot\"/><g pointer-events=\"none\" data-rv-id=\"a&gt;b@L2:arrow\"/><text pointer-events=\"none\" data-rv-id=\"hdr:v\">v</text></g>");
    }
}
