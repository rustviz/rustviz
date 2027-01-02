//! Render the normalized file exactly once, with one text element per
//! visible source line. Binding identity comes from compiler tokens.
use super::*;
use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind as K};
use unicode_width::UnicodeWidthStr;

use crate::steps::style::keyword;

// Plain ASCII can stay in the left-to-right row. Give each
// other token its own isolate, even in a list of missing names.
fn plain(row: &mut String, text: &str) {
    // A control picture is non-ASCII even when the token was ASCII.
    let escaped = xml(text);
    if text.is_ascii() {
        row.push_str(&escaped);
    } else {
        write!(row, "<tspan>{escaped}</tspan>").unwrap();
    }
}

fn token(row: &mut String, text: &str, kind: K, links: &[(u32, Port)], operator: bool) {
    let class = match kind {
        K::LineComment { .. } | K::BlockComment { .. } => "comment",
        K::Literal { .. } => "string",
        _ if !links.is_empty()
            && (operator
                || matches!(
                    kind,
                    K::Ident | K::RawIdent | K::OpenBracket | K::CloseBracket
                )) =>
        {
            let raw = xml(text);
            let p = links[0].1;
            let code = links
                .iter()
                .map(|&(owner, port)| hash(owner, port))
                .collect::<Vec<_>>()
                .join(" ");
            let color = ink(p);
            let attrs = if let Port::Function(_) = p {
                format!(r#"class="fn" data-hash="0" hash="{code}""#)
            } else {
                format!(r#"class="var" data-hash="{code}""#)
            };
            write!(
                row,
                r#"<tspan {attrs} style="--ink:var(--rv-c{color})">{raw}</tspan>"#
            )
            .unwrap();
            return;
        }
        K::Ident if keyword(text) => "kw",
        _ => {
            plain(row, text);
            return;
        }
    };
    write!(row, r#"<tspan class="{class}">{}</tspan>"#, xml(text)).unwrap();
}

pub(super) fn panel(file: &File, scene: &Scene, css: &str, links: &Links) -> (String, Vec<usize>) {
    let mut links = links.iter().peekable();
    let mut contents = vec![String::new(); file.lines.len()];
    let mut first = file.lines.clone();
    // The shebang is displayed, but it is not Rust. A stray
    // quote on that line cannot swallow later bindings.
    let mut at = rustc_lexer::strip_shebang(&file.text).unwrap_or(0);
    contents[0] = xml(&file.text[..at]);
    let mut line = 0;
    for t in tokenize(&file.text[at..], FrontmatterAllowed::Yes) {
        let end = at + t.len as usize;
        while links.peek().is_some_and(|((_, b), _)| *b <= at) {
            links.next();
        }
        let operator = links.peek().is_some_and(|((a, b), _)| {
            matches!(
                &file.text[*a..*b],
                "==" | "!=" | "<" | ">" | "<=" | ">=" | "+" | "+="
            )
        });
        let link = links
            .peek()
            .filter(|((a, b), _)| *a <= at && end <= *b)
            .map_or(&[][..], |(_, subjects)| subjects.as_slice());
        // A token can cross several empty rows. Split it first so
        // that every line break still advances the physical address.
        let mut offset = at;
        for (i, part) in file.text[at..end].split('\n').enumerate() {
            if i > 0 {
                line += 1;
            }
            if !part.is_empty()
                && file
                    .author
                    .limit(line + 1, file.lines[line])
                    .is_none_or(|end| offset < end)
            {
                // Only a whitespace token can indent a row. A literal
                // or comment can continue with significant spaces.
                if t.kind == K::Whitespace && contents[line].is_empty() {
                    first[line] += part.len();
                }
                token(&mut contents[line], part, t.kind, link, operator);
            }
            offset += part.len() + 1;
        }
        at = end;
    }
    let digits = file.lines.len().to_string().len();
    let mut width = 160;
    let mut code = String::from(r#"<g id="code">"#);
    for (i, (raw, text)) in file.text.split('\n').zip(contents).enumerate() {
        let n = i + 1;
        let row = &scene.rows[n];
        let y = usize::midpoint(row.first, row.last) + 5;
        match row.listing {
            ListingRow::Source => {}
            ListingRow::Continuation => continue,
            ListingRow::Omission(last) => {
                let range = if last == n {
                    format!("Line {n}")
                } else {
                    format!("Lines {n} to {last}")
                };
                let mut message = format!("{range} not shown");
                let mut cells = message.width();
                let mut separator = ": ";
                for (_, cut) in file.author.cuts.range(n..=last) {
                    if let crate::steps::author::Cut::Hidden(Some(name)) = *cut {
                        let raw = file.snippet(name);
                        cells += separator.len() + raw.width() + 2;
                        message.push_str(separator);
                        message.push('`');
                        plain(&mut message, raw);
                        message.push('`');
                        separator = ", ";
                    }
                }
                let x = 12 + 9 * (digits + 3);
                width = width.max(x + 9 * (cells + 1) + 20);
                write!(code, r#"<text class="code" data-rv-kind="omission" x="{x}" y="{y}" style="fill:var(--rv-comment)">{message}.</text>"#).unwrap();
                continue;
            }
        }
        let tracks = row.tracks();
        let spread = if tracks > 1 {
            format!(r#" data-rv-spread="{}""#, row.last - row.first)
        } else {
            String::new()
        };
        let raw = match file.author.limit(n, file.lines[i]) {
            Some(end) => &file.text[file.lines[i]..end],
            None => raw,
        };
        let cells = raw.width() + 4 * raw.matches('\t').count() + digits + 3;
        width = width.max(32 + 9 * cells);
        write!(code,r#"<text class="code" x="12" y="{y}" data-rv-id="code:L{n}" data-rv-kind="code_line" data-rv-line="{n}" data-rv-tracks="{tracks}"{spread}> <tspan class="line-number">{n:>digits$}  </tspan>{text}</text>"#).unwrap();
    }
    let mut result = open("code", width, scene.height, css);
    result.push_str(&code);
    result.push_str("</g></svg>");
    (result, first)
}
