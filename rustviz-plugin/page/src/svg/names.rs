//! Attribute escaping. No captions originate in this module.

pub(super) fn escape_tooltip_name(name: &str) -> String {
    let chars: Vec<char> = name.chars().collect();
    let mut out = String::with_capacity(name.len());
    let mut in_str = false;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            '&' => out.push_str("&amp;amp;"),
            '<' => out.push_str("&amp;lt;"),
            '>' => out.push_str("&amp;gt;"),
            '"' => {
                // (A char literal `'"'` opens no string.)
                let char_lit = !in_str && i > 0 && chars[i - 1] == '\'' && chars.get(i + 1) == Some(&'\'');
                if !char_lit { in_str = !in_str; }
                out.push_str("&amp;quot;");
            }
            '\\' if in_str => {
                out.push('\\');
                // (An escaped character, `\"`, doesn't end the literal.)
                if let Some(&next) = chars.get(i + 1) {
                    match next {
                        '"' => out.push_str("&amp;quot;"),
                        '&' => out.push_str("&amp;amp;"),
                        '<' => out.push_str("&amp;lt;"),
                        '>' => out.push_str("&amp;gt;"),
                        other => out.push(other),
                    }
                    i += 1;
                }
            }
            ' ' if in_str => {
                let run = chars[i..].iter().take_while(|&&c| c == ' ').count();
                if run > 1 {
                    for _ in 0..run { out.push_str("&amp;nbsp;"); }
                } else {
                    out.push(' ');
                }
                i += run;
                continue;
            }
            other => out.push(other),
        }
        i += 1;
    }
    out
}

/// A label is character data in a text element. Even there, the XML
/// delimiter `]]>` is reserved. It occurs at the end of nested arrays.
pub(crate) fn escape_label(text: &str) -> String {
    if !text.contains(['<', '&', '"']) && !text.contains("]]>") { return text.to_owned(); }
    let mut out = String::with_capacity(text.len());
    for (i, ch) in text.char_indices() {
        match ch {
            '<' => out.push_str("&lt;"),
            '>' if text[..i].ends_with("]]") => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '&' if !starts_entity(&text[i..]) => out.push_str("&amp;"),
            _ => out.push(ch),
        }
    }
    out
}

fn starts_entity(s: &str) -> bool {
    let Some(name) = s.strip_prefix('&').and_then(|r| r.split_once(';')).map(|(n, _)| n) else { return false };
    if let Some(hex) = name.strip_prefix("#x").or_else(|| name.strip_prefix("#X")) { !hex.is_empty() && hex.bytes().all(|b| b.is_ascii_hexdigit()) }
    else if let Some(dec) = name.strip_prefix('#') { !dec.is_empty() && dec.bytes().all(|b| b.is_ascii_digit()) }
    else { matches!(name, "lt" | "gt" | "amp" | "quot" | "apos") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_end_of_a_nested_array_is_character_data() {
        assert_eq!(escape_label("Box<[[u8; 1]]>"), "Box&lt;[[u8; 1]]&gt;");
        assert_eq!(escape_label("]]>"), "]]&gt;");
    }

    // bkfix3 (m_01): a run of spaces in a string literal survives HTML's
    // whitespace collapsing; spaces in code outside literals don't change.
    #[test]
    fn literal_space_runs_are_non_breaking() {
        let nb = "&amp;nbsp;";
        let q = "&amp;quot;";
        assert_eq!(escape_tooltip_name("\"   \""), format!("{q}{nb}{nb}{nb}{q}"));
        assert_eq!(escape_tooltip_name("\"a b\""), format!("{q}a b{q}"));
        assert_eq!(escape_tooltip_name("f(a,  b)"), "f(a,  b)");
        assert_eq!(escape_tooltip_name("\"x\\\"  y\""), format!("{q}x\\{q}{nb}{nb}y{q}"));
        assert_eq!(escape_tooltip_name("'\"'  == c"), format!("'{q}'  == c"));
        assert_eq!(escape_tooltip_name("a < b && c"), "a &amp;lt; b &amp;amp;&amp;amp; c");
    }

    #[test]
    fn escapes_bare_lt_and_amp_without_double_escaping() {
        assert_eq!(
            escape_label("the Vec<String> & &amp;lt; and &quot;quoted&quot; & &x"),
            "the Vec&lt;String> &amp; &amp;lt; and &quot;quoted&quot; &amp; &amp;x"
        );
    }

    #[test]
    fn capitalizes_plain_start_only_and_keeps_code_span_lowercase() {
        use rustviz_words::{caption,Fact,State,Stretch};
        let hover=|what:&str| caption([&Fact::<()>::State(Stretch::Here(
            State::Held {what:what.into(),owns:false,noun:rustviz_words::TypeName::of(rustviz_words::TypeForm::Rust("Vec<T>".parse().unwrap()))}
        ))]).words();
        assert_eq!(escape_tooltip_name(&hover("the temporary")), "The temporary holds a Vec&amp;lt;T&amp;gt;.");
        assert_eq!(escape_tooltip_name(&hover("x")), "x holds a Vec&amp;lt;T&amp;gt;.");
    }
}
