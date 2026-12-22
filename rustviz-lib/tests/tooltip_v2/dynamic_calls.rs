//! Check incremental queries on the MIR from borrow checking. Both a
//! guard's receiver and a captured value can contain inference regions.
use super::{Command, Document, Value};

fn check(panels: &Value, src: &str, method: &str) {
    let code = Document::parse(panels["code_panel"].as_str().unwrap()).unwrap();
    let timeline = Document::parse(panels["timeline_panel"].as_str().unwrap()).unwrap();
    // A successful result for just the impl above the failing function
    // would miss the call. Check its row and that row's timeline too.
    let expected = src.match_indices(method).count();
    let mut calls = 0;
    for row in code.descendants().filter(|n| n.attribute("data-rv-kind") == Some("code_line")) {
        let text = row.descendants().filter(|n| n.is_text()).filter_map(|n| n.text()).collect::<String>();
        let count = text.matches(method).count();
        if count == 0 {
            continue;
        }
        calls += count;
        let line = row.attribute("data-rv-line").unwrap();
        assert!(timeline.descendants().any(|n| {
            n.attribute("data-rv-line") == Some(line)
                && n.attribute("data-tooltip-text").is_some_and(|s| !s.trim().is_empty())
        }), "missing event on {text:?}");
    }
    assert_ne!(expected, 0);
    assert_eq!(calls, expected);
}

fn draw(fixture: &str, src: &str, method: &str) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    std::fs::create_dir(dir.join("src")).unwrap();
    std::fs::write(dir.join("src/lib.rs"), src).unwrap();
    std::fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname='example'\nversion='0.1.0'\nedition='2024'\n",
    ).unwrap();
    std::fs::write(
        dir.join("rust-toolchain.toml"),
        include_str!("../../../rust-toolchain.toml"),
    ).unwrap();
    // A binary with an entry point may resolve a different set of
    // instances from a library containing an unused function named main.
    for target in ["lib", "bin"] {
        if target == "bin" {
            std::fs::rename(tmp.path().join("src/lib.rs"), tmp.path().join("src/main.rs")).unwrap();
        }
        for mode in ["0", "1"] {
            let out = Command::new("cargo")
                .arg("rv-plugin")
                .current_dir(tmp.path())
                .env("RV3_TOOLTIP_V2", mode)
                // Query keys with inference regions only fail when hashed.
                .env("CARGO_INCREMENTAL", "1")
                .env_remove("RV3_TOOLTIP_LOG")
                .env_remove("RV3_FACTS")
                .env_remove("RV3_CONTRACT")
                .env_remove("CARGO_TARGET_DIR")
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{fixture} {target} with RV3_TOOLTIP_V2={mode}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            check(&serde_json::from_slice(&out.stdout).unwrap(), src, method);
        }
    }
}

macro_rules! case {
    ($name:ident, $source:literal) => {
        case!($name, $source, ".area()");
    };
    ($name:ident, $source:literal, $method:literal) => {
        #[test]
        fn $name() {
            draw(stringify!($name), include_str!(concat!("dynamic/", $source)), $method);
        }
    };
}
case!(guard_compares_binding_and_outer_box, "n1.rs");
case!(guard_calls_outer_box, "n2.rs");
case!(guard_calls_outer_borrow, "n3.rs");
case!(guard_calls_borrowed_element, "n4.rs");
case!(concrete_box_in_loop, "n5_nodyn.rs");
case!(ordinary_condition, "n6_if.rs");
case!(guard_and_scrutinee_call_element, "n7_slice.rs");
case!(guard_calls_borrowed_box_parameter, "n8_ref.rs");
case!(guard_uses_the_arm_binding, "k5_guard.rs");
case!(concrete_arm_binding, "k6_guard_nodyn.rs");
case!(option_reassignment, "k7_opt_dyn_assign.rs");
case!(guard_uses_box_in_pattern, "k8_guard_box.rs");
case!(guard_borrows_vec_of_str, "strings_guard.rs", ".len()");
case!(guard_borrows_vec_of_int, "numbers_guard.rs", ".len()");
case!(let_chain_borrows_vec_of_str, "strings_chain.rs", ".len()");
case!(ordinary_conjunction_borrows_vec_of_str, "strings_if.rs", ".len()");
case!(closure_captures_vec_of_str, "capture_y12.rs", "show()");
case!(closure_captures_vec_of_int, "capture_y14.rs", "show()");
case!(closure_captures_option_of_str, "capture_y15.rs", "show()");
