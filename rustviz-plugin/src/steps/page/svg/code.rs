//! Render the normalized file exactly once, with one text element per
//! visible source line. Binding identity comes from compiler tokens.
use super::*;
use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind as K};
use unicode_width::UnicodeWidthStr;

fn keyword(s: &str) -> bool {
    matches!(
        s,
        "as" | "async"
            | "await"
            | "break"
            | "const"
            | "continue"
            | "crate"
            | "dyn"
            | "else"
            | "enum"
            | "extern"
            | "false"
            | "fn"
            | "for"
            | "if"
            | "impl"
            | "in"
            | "let"
            | "loop"
            | "match"
            | "mod"
            | "move"
            | "mut"
            | "pub"
            | "ref"
            | "return"
            | "self"
            | "static"
            | "struct"
            | "super"
            | "trait"
            | "true"
            | "type"
            | "unsafe"
            | "use"
            | "where"
            | "while"
    )
}

fn token(row: &mut String, text: &str, kind: K, link: Option<(u32, Port)>) {
    let raw = xml(text);
    let class = match kind {
        K::LineComment { .. } | K::BlockComment { .. } => "comment",
        K::Literal { .. } => "string",
        K::Ident | K::RawIdent if link.is_some() => {
            let (owner, p) = link.unwrap();
            let code = hash(owner, p);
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
            row.push_str(&raw);
            return;
        }
    };
    write!(row, r#"<tspan class="{class}">{raw}</tspan>"#).unwrap();
}

pub(super) fn panel(file: &File, lines: &Lines, scene: &Scene, css: &str) -> String {
    let mut links = vec![];
    for fig in &scene.figures {
        for &(site, port) in &fig.body.tokens {
            links.push((site, fig.body.owner, port));
        }
    }
    links.sort_by_key(|(s, _, _)| s.start);
    let mut links = links.into_iter().peekable();
    let mut contents = vec![String::new(); file.lines.len()];
    let mut at = 0;
    let mut line = 0;
    for t in tokenize(&file.text, FrontmatterAllowed::No) {
        let end = at + t.len as usize;
        while links.peek().is_some_and(|(s, _, _)| s.end <= at) {
            links.next();
        }
        let link = links
            .peek()
            .filter(|(s, _, _)| s.start <= at && end <= s.end)
            .map(|&(_, o, p)| (o, p));
        for (i, part) in file.text[at..end].split('\n').enumerate() {
            if i > 0 {
                line += 1;
            }
            if !part.is_empty() {
                token(&mut contents[line], part, t.kind, link);
            }
        }
        at = end;
    }
    let digits = lines.0.iter().max().unwrap().to_string().len();
    let mut width = 160;
    let mut code = String::from(r#"<g id="code">"#);
    for (i, (raw, text)) in file.text.split('\n').zip(contents).enumerate() {
        let n = lines.number(i + 1);
        if n == 0 {
            continue;
        }
        let y = scene.rows[i + 1].first + 5;
        let cells = raw.width() + 4 * raw.matches('\t').count() + digits + 3;
        width = width.max(32 + 9 * cells);
        write!(code,r#"<text class="code" x="12" y="{y}" data-rv-id="code:L{n}" data-rv-kind="code_line" data-rv-line="{n}"> <tspan class="line-number">{n:>digits$}  </tspan>{text}</text>"#).unwrap();
    }
    let mut result = open("code", width, scene.height, css);
    result.push_str(&code);
    result.push_str("</g></svg>");
    result
}
