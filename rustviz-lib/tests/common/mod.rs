//! Helpers shared by the integration tests (`mod common;` in each).
#![allow(dead_code)]

pub mod contract;
pub mod geometry;
pub mod invariants;
pub mod marks;
pub mod oracle;
pub mod svg;

/// bkfix2 item 5: a mark whose notes all share one path label states it
/// once, as a heading line ("On the `None` path:") above the bullets it
/// qualifies. Reads such a tooltip's `<br>`-separated raw lines as the
/// qualified bullets they stand for ("• On the `None` path: `v`'s …"), so
/// a test about one clause and its path reads either form the same way.
pub fn distribute_heading(parts: Vec<&str>) -> Vec<String> {
    let bare = |t: &str| {
        let mut out = String::new();
        let mut tag = false;
        for c in t.chars() {
            match c { '<' => tag = true, '>' => tag = false, c if !tag => out.push(c), _ => {} }
        }
        out
    };
    match parts.split_first() {
        Some((head, rest)) if !rest.is_empty() && bare(head).trim_end().ends_with(':') && !bare(head).starts_with("• ")
            && rest.iter().all(|l| bare(l).starts_with("• ")) => {
            let head = head.trim_end();
            rest.iter().map(|l| {
                let at = l.find("• ").unwrap();
                format!("{}• {head} {}", &l[..at], &l[at + "• ".len()..])
            }).collect()
        }
        _ => parts.into_iter().map(str::to_owned).collect(),
    }
}

/// [`distribute_heading`] over a whole `data-tooltip-text` value.
pub fn distributed(raw: &str) -> String {
    let sep = if raw.contains("&lt;br&gt;") { "&lt;br&gt;" } else { "<br>" };
    distribute_heading(raw.split(sep).collect()).join(sep)
}
