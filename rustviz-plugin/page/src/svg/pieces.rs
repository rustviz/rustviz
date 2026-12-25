//! Pair each claim with the source of its inputs. Byte positions are
//! independent of the shape of the timeline and of inserted blank rows.
use super::rv_attrs::{Mark, MarkKind};
use crate::{code::CodeLines, plan::Piece, width::svg_offset};
use rustviz_words::{Caption, Panel};
use serde::Serialize;
use std::num::NonZeroUsize;

pub(crate) struct Written<'a> {
    pub starts: &'a [usize],
    pub code: &'a CodeLines,
    pub panel: &'a Panel,
}

/// A span may occupy several code lines. Only the first of them
/// needs a number. Each segment skips the line number and gutter.
type Segment = (usize,usize,usize);

#[derive(Serialize)]
struct Item {
    #[serde(skip_serializing_if="Option::is_none")]
    heading: Option<&'static str>,
    text: String,
    pieces: Vec<usize>,
}

#[derive(Serialize, Default)]
pub(super) struct Details {
    pieces: Vec<Vec<Segment>>,
    items: Vec<Item>,
}
impl Details {
    fn include(&mut self,lines:Vec<Segment>) -> Option<usize> {
        if lines.is_empty() { return None; }
        if let Some(i)=self.pieces.iter().position(|l|l==&lines) { return Some(i+1); }
        self.pieces.push(lines);
        Some(self.pieces.len())
    }

    pub fn attribute(&self,out:&mut String) {
        // This value is XML text. Its decoded strings are passed to
        // textContent, so they never have a second level of markup.
        out.push_str("data-rv-details=\"");
        let json=serde_json::to_string(self).unwrap();
        for c in json.chars() {
            match c {
                '"' => out.push_str("&quot;"),
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                _=> out.push(c),
            }
        }
        out.push('"');
        out.push(' ');
    }
}

impl Written<'_> {
    fn segments(&self, Piece(lo,hi):Piece)->Vec<Segment> {
        let mut result=Vec::new();
        let first=self.starts.partition_point(|&s|s<=lo).saturating_sub(1);
        for (i,&start) in self.starts.iter().enumerate().skip(first) {
            if start>=hi { break; }
            let row=NonZeroUsize::new(i+1).unwrap();
            let Some(number)=self.panel.row(row) else {continue};
            let Some(line)=self.code.0.get(&row.get()) else {continue};
            let text=&line.text;
            let a=lo.saturating_sub(start);
            let b=(hi-start).min(text.len());
            let Some(written)=text.get(a..b) else {continue};
            if written.trim().is_empty() {continue;}
            let from=b-written.trim_start().len();
            let to=a+written.trim_end().len();
            result.push((number.number().get(),svg_offset(&text[..from]),svg_offset(&text[..to])));
        }
        result
    }

    pub(super) fn explain(&self,mark:&Mark,caption:&Caption)->(String,Details) {
        let mut details=Details::default();
        let mut reasons=mark.reason.parts.iter().flat_map(|(_,m)|m.explained());
        if matches!(mark.kind, MarkKind::Call | MarkKind::Function) {
            let mut names=Vec::new();
            for sign in reasons.filter_map(|r| r.site.sign.as_ref()) {
                let text=sign.name.as_str();
                let index=sign.token.and_then(|p|details.include(self.segments(p)));
                if let Some(item)=details.items.iter_mut().find(|b|b.text==text) {
                    if let Some(n)=index.filter(|n|!item.pieces.contains(n)) {item.pieces.push(n);}
                } else {
                    names.push(text);
                    details.items.push(Item {heading:None,text:text.into(),pieces:index.into_iter().collect()});
                }
            }
            return (names.join("\n"),details);
        }
        let inputs:Vec<_>=reasons.by_ref().map(|r|r.site.piece).collect();
        for bullet in caption.bullets() {
            let mut pieces=Vec::new();
            for i in bullet.inputs {
                if let Some(n)=inputs[i].and_then(|p| details.include(self.segments(p)))
                        .filter(|n|!pieces.contains(n)) {pieces.push(n);}
            }
            details.items.push(Item {heading:bullet.heading,text:bullet.text,pieces});
        }
        (caption.words(),details)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_expression_can_cross_hidden_lines_tabs_and_multibyte_tokens() {
        let code=["\t甲😀(x,", "  skip", "  y);"];
        let source=code.join("\n");
        let starts=[0,code[0].len()+1,source.find("  y").unwrap()];
        let visible=Panel::hiding([NonZeroUsize::new(2).unwrap()]);
        let code=CodeLines::new(&code.into_iter().enumerate().map(|(i,l)|(i+1,l.to_owned())).collect());
        let written=Written {starts:&starts,code:&code,panel:&visible};
        let piece=Piece(1,source.len()-1);
        assert_eq!(written.segments(piece),[(1,4,10),(2,2,4)]);
        assert_eq!(written.segments(Piece(1,4)),[(1,4,5)]);
        assert!(written.segments(Piece(starts[1],starts[2])).is_empty());
    }
}
