//! Cell widths on the code panel. Tabs advance to the next tab stop.
//! The compiler shows bidi controls as one visible replacement character.
use unicode_width::UnicodeWidthChar;

const TAB_WIDTH: usize = 4;

pub fn char_columns(c: char) -> usize {
    match c {
        '\t' => TAB_WIDTH,
        '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => 1,
        c => c.width().unwrap_or(1),
    }
}

/// The browser addresses SVG text in UTF-16 units. Tab expansion
/// still uses terminal columns, even after a wide character.
pub(crate) fn svg_offset(prefix: &str) -> usize {
    let mut col = 0;
    let mut offset = 0;
    for c in prefix.chars() {
        let width = if c == '\t' { TAB_WIDTH - col % TAB_WIDTH } else { char_columns(c) };
        col += width;
        offset += if c == '\t' { width } else { c.len_utf16() };
    }
    offset
}

/// Columns a raw source line takes in the code panel, tabs expanded to
/// the next tab stop (`expand_tabs`). Counting bytes made a line with
/// non-ASCII text look wider than it is, and one indented with tabs
/// narrower (#1160).
pub fn display_width(line: &str) -> usize {
    line.chars().fold(0, |col, c| match c {
        '\t' => col + TAB_WIDTH - col % TAB_WIDTH,
        _ => col + char_columns(c),
    })
}

/// Replace each tab in an annotated code line (escaped HTML with
/// `<tspan>` markup) with spaces up to the next tab stop. SVG text draws
/// a tab as one space, so tab-indented code lost its indentation (#1160).
/// Markup takes no columns and an entity (`&amp;`) takes one.
pub fn expand_tabs(line: &str) -> String {
    if !line.contains('\t') {
        return line.to_owned();
    }
    let mut out = String::with_capacity(line.len() + 8);
    let mut col = 0;
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '\t' => {
                let n = TAB_WIDTH - col % TAB_WIDTH;
                out.extend(std::iter::repeat_n(' ', n));
                col += n;
            }
            '<' => {
                out.push(c);
                for d in chars.by_ref() {
                    out.push(d);
                    if d == '>' {
                        break;
                    }
                }
            }
            '&' => {
                out.push(c);
                for d in chars.by_ref() {
                    out.push(d);
                    if d == ';' {
                        break;
                    }
                }
                col += 1;
            }
            _ => {
                out.push(c);
                col += char_columns(c);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_expand_to_the_next_tab_stop_skipping_markup() {
        assert_eq!(expand_tabs("\tlet x;"), "    let x;");
        assert_eq!(expand_tabs("\t\tlet x;"), "        let x;");
        // `<tspan ...>` takes no columns, `&amp;` takes one.
        assert_eq!(
            expand_tabs("<tspan data-hash=\"1\">ab</tspan>\tc"),
            "<tspan data-hash=\"1\">ab</tspan>  c"
        );
        assert_eq!(expand_tabs("&amp;\tx"), "&amp;   x");
        assert_eq!(expand_tabs("no tabs"), "no tabs");
    }

    #[test]
    fn display_width_counts_columns_not_bytes() {
        assert_eq!(display_width("café"), 4);
        assert_eq!(display_width("\tx"), 5);
        assert_eq!(display_width("名前"), 4);
    }
}
