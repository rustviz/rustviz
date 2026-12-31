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
