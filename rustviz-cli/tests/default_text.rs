//! What `rustviz svg` and `rustviz html` write with nothing set.
use std::{fs, path::Path, process::Command};

#[test]
fn the_marks_have_their_texts() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("default_text");
    fs::create_dir_all(&dir).unwrap();
    let input = dir.join("moved.rs");
    let src = "fn main() {\n    let s = String::from(\"a\");\n    let t = s;\n    println!(\"{t}\");\n}\n";
    fs::write(&input, src).unwrap();
    std::env::set_var("RV_RUNNER", "local");
    let plugin = rustviz_lib::Rustviz::new(src).unwrap();
    for (command, output) in [("svg", "moved.timeline.svg"), ("html", "moved.html")] {
        let written = dir.join(output);
        let _ = fs::remove_file(&written);
        let out = Command::new(env!("CARGO_BIN_EXE_rustviz"))
            .arg(command)
            .arg(&input)
            .env("RV_RUNNER", "local")
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let text = fs::read_to_string(&written).unwrap();
        assert!(rustviz_lib::mark_text(&text, "s>t@L3:arrow:move").is_some(), "{command}: the arrow from s to t says nothing");
        // Both panels are the plugin's, whole and unchanged. (On the page
        // each has a class more on its first tag.)
        let code = if command == "svg" { fs::read_to_string(dir.join("moved.code.svg")).unwrap() } else { text.clone() };
        for (panel, page) in [(plugin.timeline_panel_string(), &text), (plugin.code_panel_string(), &code)] {
            let inside = panel.split_once("<svg").unwrap().1;
            assert!(page.contains(inside), "{command}: a panel isn't the plugin's");
        }
    }
}

/// What the figure leaves out is printed (`rustviz-lib/tests/async_code.rs`
/// says when).
#[test]
fn the_cli_prints_the_note_on_async_code() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("async_note");
    fs::create_dir_all(&dir).unwrap();
    let input = dir.join("len.rs");
    fs::write(&input, "async fn len(s: String) -> usize {\n    s.len()\n}\nfn main() {\n    drop(len(String::from(\"a\")));\n}\n").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_rustviz"))
        .arg("svg")
        .arg(&input)
        .env("RV_RUNNER", "local")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stderr}");
    let note = format!("note: {}: RustViz doesn't draw what happens inside async code.", input.display());
    assert_eq!(stderr.lines().filter(|l| *l == note).count(), 1, "{stderr}");
    assert!(!stderr.contains("warning: "), "{stderr}");
}

/// Whoever is sent the page alone sees what is missing from it as well.
#[test]
fn the_html_page_says_what_is_left_out() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("html_note");
    fs::create_dir_all(&dir).unwrap();
    for (name, src, notes) in [
        ("async", "async fn len(s: String) -> usize {\n    s.len()\n}\nfn main() {\n    drop(len(String::from(\"a\")));\n}\n",
         &["<p class=\"rv-note\"><b>Note:</b> RustViz doesn't draw what happens inside async code.</p>"][..]),
        ("plain", "fn main() {\n    let s = String::from(\"a\");\n    drop(s);\n}\n", &[]),
    ] {
        let input = dir.join(format!("{name}.rs"));
        fs::write(&input, src).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_rustviz"))
            .arg("html")
            .arg(&input)
            .env("RV_RUNNER", "local")
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let page = fs::read_to_string(dir.join(format!("{name}.html"))).unwrap();
        let shown: Vec<_> = page.lines().map(str::trim).filter(|l| l.contains("class=\"rv-note\"")).collect();
        assert_eq!(shown, notes, "{name}");
    }
}

/// A page wider than the window scrolls: the panels keep their width, and
/// nothing has a fixed height a scroll bar would cut into. On paper it is light.
#[test]
fn a_wide_figure_is_not_cut_off() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("wide");
    fs::create_dir_all(&dir).unwrap();
    let input = dir.join("wide.rs");
    fs::write(&input, "fn main() {}\n").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_rustviz")).arg("html").arg(&input).env("RV_RUNNER", "local").output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let page = fs::read_to_string(dir.join("wide.html")).unwrap();
    let style = page.split_once("<style>").unwrap().1.split_once("</style>").unwrap().0;
    assert!(style.contains(".vis-container > svg { flex-shrink: 0;") && style.contains("width: max-content;"), "{style}");
    assert!(style.contains("@media screen and (prefers-color-scheme: dark)"), "{style}");
    assert!(page.contains("<div class=\"vis-container\" onmouseenter="), "a fixed height");
}
