//! These tests go through the ordinary Cargo subcommand. Creating
//! files inside a per-driver callback would let a later failure leave
//! behind what looks like a successful publication.
use super::Value;
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

fn run(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cargo-rv-plugin"))
        .current_dir(root)
        .env("CARGO_TARGET_DIR", root.join("target"))
        .env("RUSTVIZ_STRICT", "1")
        .env("CARGO_NET_OFFLINE", "true")
        .arg("rv-plugin")
        .args(args)
        .output()
        .unwrap()
}

fn success(out: Output) -> Output {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    out
}

#[test]
fn ordinary_cargo_emits_only_the_verified_page_and_writes_after_success() {
    let temp = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let root = temp.path();
    let src = root.join("src");
    fs::create_dir_all(src.join("inner")).unwrap();
    fs::write(
        root.join("Cargo.toml"),
        "[package]\nname='pages'\nversion='0.1.0'\nedition='2024'\n[workspace]\n",
    )
    .unwrap();
    fs::write(src.join("lib.rs"), "mod inner; pub fn library() {}").unwrap();
    fs::write(src.join("main.rs"), "fn main() {}").unwrap();
    fs::write(src.join("inner/mod.rs"), include_str!("5/receipts.rs")).unwrap();
    let selected = ["--file", "src/inner/mod.rs"];
    let plain = success(run(root, &selected));
    assert_eq!(plain.stdout, success(run(root, &selected)).stdout);
    assert_eq!(
        plain.stdout,
        success(run(root, &["--lesson", "page", selected[0], selected[1]])).stdout
    );
    let page: Value = serde_json::from_slice(&plain.stdout).unwrap();
    assert_eq!(page["inventory"][1]["name"], "inner::receipts");
    let code = src.join("inner/vis_code.svg");
    let timeline = src.join("inner/vis_timeline.svg");
    let write = ["--write-to-cwd", selected[0], selected[1]];
    assert!(!code.exists() && !timeline.exists());
    let files = success(run(root, &write));
    assert!(files.stdout.is_empty());
    assert!(String::from_utf8_lossy(&files.stderr).contains(page["notes"][0].as_str().unwrap()));
    assert_eq!(fs::read_to_string(&code).unwrap(), page["code_panel"]);
    assert_eq!(
        fs::read_to_string(&timeline).unwrap(),
        page["timeline_panel"]
    );
    // The command uses a normal incremental workspace. Local region
    // indices must never reach a stable hash, even inside a reborrow.
    fs::write(src.join("inner/mod.rs"), include_str!("16/reservations.rs")).unwrap();
    let updated = success(run(root, &selected));
    assert_eq!(updated.stdout, success(run(root, &selected)).stdout);
    let newer: Value = serde_json::from_slice(&updated.stdout).unwrap();
    assert!(newer["notes"].is_null());
    assert_eq!(newer["inventory"].as_array().unwrap().len(), 7);
    assert!(newer["timeline_panel"]
        .as_str()
        .unwrap()
        .contains("format! borrows words immutably"));
    assert!(newer["timeline_panel"]
        .as_str()
        .unwrap()
        .contains("has reserved a mutable borrow"));

    fs::write(&code, "previous code").unwrap();
    fs::write(&timeline, "previous timeline").unwrap();
    fs::write(src.join("main.rs"), "fn main() { does_not_compile(); }").unwrap();
    let fail = run(root, &write);
    assert!(!fail.status.success() && fail.stdout.is_empty());
    assert_eq!(fs::read_to_string(&code).unwrap(), "previous code");
    assert_eq!(fs::read_to_string(&timeline).unwrap(), "previous timeline");
}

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

#[test]
fn a_project_can_make_an_unused_binding_a_compilation_error() {
    let temp = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let root = temp.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(
        root.join("Cargo.toml"),
        "[package]\nname='levels'\nversion='0.1.0'\nedition='2024'\n[workspace]\n[lints.rust]\nwarnings='deny'\n",
    )
    .unwrap();
    let input = root.join("src/main.rs");
    fs::write(&input, "fn main() { let x = 5; }").unwrap();
    let rejected = run(root, &[]);
    assert!(!rejected.status.success() && rejected.stdout.is_empty());
    let err = String::from_utf8_lossy(&rejected.stderr);
    assert!(err.contains("unused variable"), "{err}");
    fs::write(input, "fn main() { let _x = 5; }").unwrap();
    let accepted = success(run(root, &[]));
    let page: Value = serde_json::from_slice(&accepted.stdout).unwrap();
    assert_eq!(page["inventory"][0]["drawn"], true);
}

#[test]
fn diagnostics_belong_to_the_program_irrespective_of_what_gets_drawn() {
    let temp = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let root = temp.path();
    let input = root.join("src/main.rs");
    fs::create_dir(root.join("src")).unwrap();
    fs::write(
        root.join("Cargo.toml"),
        "[package]\nname='limits'\nversion='0.1.0'\nedition='2024'\n[workspace]\n",
    )
    .unwrap();

    let error = |src: &str, msg: &str| {
        fs::write(&input, src).unwrap();
        let out = run(root, &[]);
        assert!(!out.status.success() && out.stdout.is_empty(), "{src}");
        let s = String::from_utf8(out.stderr).unwrap();
        assert!(s.contains(msg), "{s}");
        for noise in ["-Ztrack-diagnostics", "&'?", "compiler/rustc_"] {
            assert!(!s.contains(noise), "{s}");
        }
        s
    };
    let bad_types = error(r#"fn main() { let s = "x" + "y"; }"#, "E0369");
    assert!(bad_types.contains("`&str`"), "{bad_types}");
    for src in [
        "fn main() { let n = 1/0; }",
        "fn main() { if true {} let n = 1/0; }",
        "fn bad()->i32{1/0} // rustviz: skip\nfn main(){ let n=bad(); }",
        "fn bad()->i32{[1][1]} // rustviz: hide\nfn main(){ let n=bad(); }",
        "fn bad()->i32{[1][1]}\nfn main(){ let n=bad(); }",
    ] {
        error(src, "unconditional_panic");
    }
    error(
        "fn main(){ if true {} let n: u8 = 255+1; }",
        "arithmetic_overflow",
    );
    // The compiler applies the actual lint levels and expectations.
    for level in ["allow", "expect"] {
        for (choice, drawn) in [("if true {}", true), ("match true { _b => () }", false)] {
            let src = format!("#![deny(unfulfilled_lint_expectations)]\n#[{level}(unconditional_panic)]\nfn bad() -> i32 {{ {choice} 1/0 }}\nfn main() {{ let n = bad(); }}");
            fs::write(&input, src).unwrap();
            let output = success(run(root, &[]));
            let p: Value = serde_json::from_slice(&output.stdout).unwrap();
            assert_eq!(p["inventory"][0]["drawn"], drawn);
            assert_eq!(p["inventory"][1]["drawn"], true);
        }
    }
}
