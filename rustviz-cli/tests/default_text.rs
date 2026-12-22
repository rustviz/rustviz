//! `rustviz svg` and `rustviz html` write V2 text with nothing set
//! (`rustviz-lib/tests/default_text.rs` covers the opt-out).
use std::{fs, path::Path, process::Command};

#[test]
fn the_cli_writes_v2_text() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("default_text");
    fs::create_dir_all(&dir).unwrap();
    let input = dir.join("moved.rs");
    fs::write(&input, "fn main() {\n    let s = String::from(\"a\");\n    let t = s;\n    println!(\"{t}\");\n}\n").unwrap();
    for (command, output) in [("svg", "moved.timeline.svg"), ("html", "moved.html")] {
        let written = dir.join(output);
        let _ = fs::remove_file(&written);
        let out = Command::new(env!("CARGO_BIN_EXE_rustviz"))
            .arg(command)
            .arg(&input)
            .env("RV_RUNNER", "local")
            .env_remove("RV3_TOOLTIP_V2")
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let text = fs::read_to_string(&written).unwrap();
        assert!(text.contains("data-rv-proofs=") && text.contains("data-tooltip-brief="), "{command} wrote V1 text");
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
        .env_remove("RV3_TOOLTIP_V2")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stderr}");
    let note = format!("note: {}: RustViz doesn't draw what happens inside async code.", input.display());
    assert_eq!(stderr.lines().filter(|l| *l == note).count(), 1, "{stderr}");
    assert!(!stderr.contains("warning: "), "{stderr}");
}
