//! The existing markup fixtures include already linked words and XML
//! entities. Derive lexical ranges from their unmarked source, as in the
//! driver, and put those colours on the original linked line.
use crate::checker::file::Tokens;
use rustviz_page::code::{CodeLines, Line, Word};
fn hl(line: &str) -> String {
    hl_lines(line).remove(0)
}
fn hl_lines(text: &str) -> Vec<String> {
    let mut plain = String::new();
    let mut code = CodeLines::default();
    for (i, line) in text.lines().enumerate() {
        let xml = format!("<line>{line}</line>");
        let doc = roxmltree::Document::parse(&xml).unwrap();
        let mut row = Line {
            text: String::new(),
            words: vec![],
        };
        for child in doc.root_element().children() {
            let from = row.text.len();
            row.text.push_str(child.text().unwrap_or_default());
            if child.is_element() {
                let hash = child.attribute("data-hash").unwrap().parse().unwrap();
                row.words.push(Word {
                    from,
                    to: row.text.len(),
                    hash,
                    function: false,
                });
            }
        }
        plain.push_str(&row.text);
        plain.push('\n');
        code.0.insert(i + 1, row);
    }
    let tokens = Tokens::read(&plain);
    code.panels(&tokens.syntax)
        .1
        .lines()
        .map(str::to_owned)
        .collect()
}

#[test]
fn coincident_links_do_not_shift_following_strings() {
    let text = r#"Q { n, s: "sample" }"#;
    let mut code = CodeLines::new(&[(1, text.into())].into_iter().collect());
    for hash in [1, 2] {
        code.add(
            1,
            Word {
                from: 4,
                to: 5,
                hash,
                function: false,
            },
        );
    }
    let s = code.panels(&Tokens::read(text).syntax).1;
    assert_eq!(
        s.trim(),
        r#"Q { <tspan data-hash="1"><tspan data-hash="2">n</tspan></tspan>, s: <tspan class="string">"sample"</tspan> }"#
    );
}

#[test]
fn all_character_widths_match_the_compiler() {
    for ch in char::MIN..=char::MAX {
        assert_eq!(
            rustviz_page::width::char_columns(ch),
            rustc_span::char_width(ch),
            "{ch:?}"
        );
    }
}

#[test]
fn keywords_get_classed_spans() {
    let h = hl("let x = 5;");
    assert!(h.contains("<tspan class=\"kw\">let</tspan>"), "got: {}", h);
}

#[test]
fn keyword_letters_inside_a_non_ascii_identifier_are_not_a_keyword() {
    // `ü` used to end the ASCII-only identifier scan, so the `fn`
    // after it was classed as a keyword (#1160).
    assert_eq!(
        hl("let fürfn = 1;"),
        "<tspan class=\"kw\">let</tspan> fürfn = 1;"
    );
    assert_eq!(
        hl("let größe = 2;"),
        "<tspan class=\"kw\">let</tspan> größe = 2;"
    );
}

#[test]
fn non_keyword_identifier_is_left_alone() {
    let h = hl("foo(bar);");
    assert!(!h.contains("class=\"kw\""), "got: {}", h);
    assert!(h.contains("foo(bar);"));
}

#[test]
fn line_comment_to_eol() {
    let h = hl("let x = 5; // a note");
    assert!(h.contains("<tspan class=\"comment\">// a note</tspan>"));
    // The `let` before the comment should still be a kw.
    assert!(h.contains("<tspan class=\"kw\">let</tspan>"));
}

#[test]
fn string_literal_classed() {
    let h = hl(r#"let s = "hello";"#);
    assert!(h.contains("<tspan class=\"string\">\"hello\"</tspan>"));
    assert!(h.contains("<tspan class=\"kw\">let</tspan>"));
}

#[test]
fn escaped_quote_inside_string_does_not_terminate() {
    let h = hl(r#"let s = "a\"b";"#);
    assert!(
        h.contains(r#"<tspan class="string">"a\"b"</tspan>"#),
        "got: {}",
        h
    );
}

#[test]
fn existing_annotation_tspan_passes_through() {
    let line = r#"let <tspan data-hash="3">x</tspan> = 5;"#;
    let h = hl(line);
    assert!(h.contains(r#"<tspan data-hash="3">x</tspan>"#));
    assert!(h.contains("<tspan class=\"kw\">let</tspan>"));
}

#[test]
fn keyword_substring_inside_identifier_is_not_classed() {
    let h = hl("let_var = 5;");
    assert!(!h.contains("class=\"kw\""), "got: {}", h);
}

#[test]
fn block_comment_single_line() {
    let h = hl("let /* note */ x = 5;");
    assert!(h.contains(r#"<tspan class="comment">/* note */</tspan>"#));
    assert!(h.contains("<tspan class=\"kw\">let</tspan>"));
}

#[test]
fn html_entities_in_unannotated_text_pass_through() {
    let h = hl("let r = &amp;x;");
    assert!(h.contains("<tspan class=\"kw\">let</tspan>"));
    assert!(h.contains("&amp;x;"));
    assert!(!h.contains("class=\"kw\">amp"));
}

// --- Multi-line block comments ---

#[test]
fn a_block_comment_goes_on_over_lines() {
    let h = hl_lines("let x = 5; /* start\n    middle line\n\nend */ let y = 6;");
    assert_eq!(
        h,
        [
            r#"<tspan class="kw">let</tspan> x = 5; <tspan class="comment">/* start</tspan>"#,
            r#"<tspan class="comment">    middle line</tspan>"#,
            r#"<tspan class="comment"></tspan>"#,
            r#"<tspan class="comment">end */</tspan> <tspan class="kw">let</tspan> y = 6;"#,
        ]
    );
    // Rust's block comments nest.
    assert_eq!(
        hl("/* a /* b */ let */ let"),
        r#"<tspan class="comment">/* a /* b */ let */</tspan> <tspan class="kw">let</tspan>"#
    );
}

// --- Quotes that open no string (broken XML before) ---

#[test]
fn a_string_goes_on_over_lines() {
    let h = hl_lines("let s = \"a \\\n  let b\"; let <tspan data-hash=\"1\">t</tspan> = 1;");
    assert_eq!(h, [
            "<tspan class=\"kw\">let</tspan> s = <tspan class=\"string\">\"a \\</tspan>",
            "<tspan class=\"string\">  let b\"</tspan>; <tspan class=\"kw\">let</tspan> <tspan data-hash=\"1\">t</tspan> = 1;",
        ]);
}

#[test]
fn a_quote_character_opens_no_string() {
    for quote in ["'\"'", "b'\"'", "'\\\"'"] {
        let line = format!("f({quote}, <tspan data-hash=\"1\">t</tspan>);");
        assert_eq!(hl(&line), line);
    }
}

#[test]
fn a_variable_in_a_format_string_keeps_its_own_span() {
    assert_eq!(
        hl(r#""a {<tspan data-hash="1">t</tspan>}";"#),
        r#"<tspan class="string">"a {</tspan><tspan data-hash="1">t</tspan><tspan class="string">}"</tspan>;"#
    );
}

#[test]
fn escaped_text_is_read_as_written() {
    assert_eq!(
        hl(r#"a &lt; b &amp;&amp; "&lt;\"&gt;" // &amp;"#),
        r#"a &lt; b &amp;&amp; <tspan class="string">"&lt;\"&gt;"</tspan> <tspan class="comment">// &amp;</tspan>"#
    );
}

// --- Prefixed string literals ---

#[test]
fn raw_string_prefix_classed_with_prefix() {
    let h = hl(r#"let s = r"hello";"#);
    assert!(
        h.contains(r#"<tspan class="string">r"hello"</tspan>"#),
        "got: {}",
        h
    );
}

#[test]
fn byte_string_prefix_classed_with_prefix() {
    let h = hl(r#"let s = b"hi";"#);
    assert!(
        h.contains(r#"<tspan class="string">b"hi"</tspan>"#),
        "got: {}",
        h
    );
}

#[test]
fn byte_raw_string_prefix_classed() {
    let h = hl(r#"let s = br"x";"#);
    assert!(
        h.contains(r#"<tspan class="string">br"x"</tspan>"#),
        "got: {}",
        h
    );
}

#[test]
fn c_string_prefix_classed() {
    let h = hl(r#"let s = c"x";"#);
    assert!(
        h.contains(r#"<tspan class="string">c"x"</tspan>"#),
        "got: {}",
        h
    );
}

#[test]
fn raw_string_with_hashes_classed() {
    // r#"a"b"# — embedded `"` doesn't terminate.
    let h = hl(r##"let s = r#"a"b"#;"##);
    assert!(
        h.contains(r##"<tspan class="string">r#"a"b"#</tspan>"##),
        "got: {}",
        h
    );
}

#[test]
fn raw_string_inside_does_not_apply_backslash_escape() {
    // In r"a\", the backslash is literal: the string ends at the next `"`.
    let h = hl(r#"let s = r"a\";"#);
    assert!(
        h.contains(r#"<tspan class="string">r"a\"</tspan>"#),
        "got: {}",
        h
    );
}

#[test]
fn lone_r_identifier_is_not_treated_as_string_prefix() {
    // `r` followed by a non-quote char must stay a plain identifier.
    let h = hl("let r = 5;");
    assert!(!h.contains("class=\"string\""), "got: {}", h);
    assert!(h.contains("<tspan class=\"kw\">let</tspan>"));
}

#[test]
fn identifier_starting_with_r_is_not_a_prefix() {
    // `range` shouldn't be split into `r` + `ange`.
    let h = hl("let range = 0..10;");
    assert!(!h.contains("class=\"string\""));
    assert!(h.contains("range"));
}

#[test]
fn closing_pieces_keep_the_last_token_and_exact_interior_spans() {
    let text = r###"if xβ > 10_i32 { r#type => "x {val}", 2.0, r##"text"##, continue }"###;
    let tokens = Tokens::read(text);
    let words = &tokens.lexemes;
    for part in ["xβ", "10_i32", "r#type", "\"x {val}\"", "2.0", "r##\"text\"##", "continue", "}"] {
        let lo = text.rfind(part).unwrap();
        let hi = lo + part.len();
        let last = hi - part.chars().next_back().unwrap().len_utf8();
        assert_eq!(&text[words.start(last, hi)..hi], part);
        assert_eq!(words.start(0, hi), 0);
    }
    let at = text.find("val").unwrap();
    assert_eq!(words.start(at, at + 3), at);
}
