//! What a figure leaves out is said in the terminal and on the page, there as
//! text whatever is in it.
#![cfg(unix)]
use std::{env, fs, path::Path, process::Command};

#[test]
fn a_note_is_printed_and_escaped_on_the_page() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("a_note");
    fs::create_dir_all(&dir).unwrap();
    let input = dir.join("moved.rs");
    fs::write(&input, "// a note\nfn main() {}\n").unwrap();
    let fake = concat!(env!("CARGO_MANIFEST_DIR"), "/../rustviz-lib/tests/fixtures/a_note");
    for command in ["svg", "html"] {
        let out = Command::new(env!("CARGO_BIN_EXE_rustviz"))
            .arg(command)
            .arg(&input)
            .env("PATH", format!("{fake}:{}", env::var("PATH").unwrap()))
            .env("RV_RUNNER", "local")
            .env("RV_RENDER_CACHE", "0")
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{stderr}");
        assert!(stderr.contains(&format!("note: {}: RustViz left out <this>", input.display())), "{command}: {stderr}");
    }
    let page = fs::read_to_string(dir.join("moved.html")).unwrap();
    assert!(page.contains("<b>Note:</b> RustViz left out &lt;this&gt;</p>"), "{page}");
}
