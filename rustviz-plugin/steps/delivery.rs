use std::fs;

#[test]
fn a_shebang_is_text_even_when_it_looks_like_an_open_comment() {
    let temp = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let path = temp.path().join("shebang.rs");
    fs::write(&path,"#!/usr/bin/env tool /*\nfn moved(s:String) { let t=s; }\nfn omit(s:String) {} // rustviz: skip\n").unwrap();
    let page = super::output("page", "shebang", &path);
    assert_eq!(page["inventory"][0]["decision"], "Inside");
    assert_eq!(page["inventory"][1]["decision"], "Author");
    assert!(page["code_panel"]
        .as_str()
        .unwrap()
        .contains("#!/usr/bin/env tool /*"));
    assert!(page["timeline_panel"]
        .as_str()
        .unwrap()
        .contains("s moves into t."));
}

#[test]
fn direction_marks_and_unlinked_names_cannot_reorder_the_row() {
    let temp = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let path = temp.path().join("direction.rs");
    // U+200E and U+200F are Rust whitespace. With prose layout both
    // calls can look like g(x,0), and both assignments can run backwards.
    fs::write(
        &path,
        concat!(
            "fn g(a:i32,b:i32)->i32{a}\n",
            "fn first(x:i32)->i32{g(\u{200e}\u{200e}\u{200e}x,0)}\n",
            "fn second(x:i32)->i32{g(\u{200f}0,x\u{200f}\u{200e})}\n",
            "fn local(a:()){let \u{200f}b=a\u{200f};}\n",
            "fn א(mut x:(),y:()){x=y;} fn ב(){}\n",
        ),
    )
    .unwrap();
    let page = super::output("page", "direction", &path);
    assert!(page.get("notes").is_none());
    let code = page["code_panel"].as_str().unwrap();
    assert!(code.contains("text.code { direction:ltr; unicode-bidi:isolate-override; }"));
    assert!(code.contains("text.code > tspan { unicode-bidi:isolate; }"));
    let src = roxmltree::Document::parse(code).unwrap();
    let isolates: Vec<_> = src
        .descendants()
        .filter(|n| n.has_tag_name("tspan") && !n.has_attribute("class"))
        .map(|n| n.text().unwrap())
        .collect();
    assert_eq!(
        isolates,
        [
            "\u{200e}\u{200e}\u{200e}",
            "\u{200f}",
            "\u{200f}\u{200e}",
            " \u{200f}",
            "\u{200f}",
            "א",
            "ב",
        ]
    );
}
