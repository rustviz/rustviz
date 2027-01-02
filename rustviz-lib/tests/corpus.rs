//! Render every installed-plugin fixture, including old crash examples.
//! Book and issue programs have dedicated suites with the same verifier.
//! Source rows, claims, identity, omission reasons and the two real edits
//! at each offered gap replace the former loan and branch assertions.
mod common;

use common::{page, read as read_corpus};
use rustviz_lib::{Function, Notice, Rustviz};
use std::{
    env, fs,
    path::{Path, PathBuf},
};

fn inputs() -> Vec<String> {
    let dirs = [
        ("", 1428),
        ("edition2024", 219),
        ("known_bugs", 103),
        ("geometry_1907", 68),
    ];
    for entry in fs::read_dir(common::root()).unwrap() {
        let entry = entry.unwrap();
        if entry.path().is_dir() {
            let name = entry.file_name();
            assert!(
                name == "book" || name == "rv3_issues" || dirs.iter().any(|&(d, _)| name == d),
                "add a test suite for {name:?}"
            );
        }
    }
    let mut names = vec![];
    for (dir, minimum) in dirs {
        let ids = common::files(dir);
        assert!(ids.len() >= minimum, "{dir:?} shrank to {}", ids.len());
        for id in ids {
            names.push(if dir.is_empty() {
                id
            } else {
                format!("{dir}/{id}")
            });
        }
    }
    if let Some(extra) = env::var_os("RV_INVARIANTS_EXTRA") {
        for file in fs::read_dir(extra).unwrap() {
            let path = file.unwrap().path();
            if path.extension().is_some_and(|ext| ext == "rs") {
                let full = path.canonicalize().unwrap().with_extension("");
                names.push(full.to_str().unwrap().to_owned());
            }
        }
    }
    if let Ok(only) = env::var("RV_INVARIANTS_ONLY") {
        names.retain(|name| {
            only.split(',')
                .any(|p| !p.is_empty() && name.starts_with(p))
        });
    }
    names.sort();
    names
}

#[test]
fn corpus_all_fixtures_produce_well_formed_svg() {
    let cases: Vec<_> = inputs()
        .into_iter()
        .map(|name| {
            let src = read_corpus(&name);
            (name, src, ())
        })
        .collect();
    common::run("corpus", &cases, "RV_JOBS", |name, _, page, _| {
        let drawn = |name| {
            page.inventory()
                .iter()
                .find(|f| f.name == name)
                .unwrap()
                .drawn
        };
        match name {
            // This series of calls and prints makes more reference
            // expressions than new loans. It fits with all six calls.
            "fn_ret_ref_arg_lists" => assert!(drawn("main")),
            "moved_ref_state" | "mutref_moved_on" => {
                assert!(drawn("main"));
                let timeline = page.timeline_panel_string();
                assert!(timeline.contains("q moves into q2."));
                assert!(timeline.contains("q2 is a mutable reference to t."));
                assert!(timeline.contains("so you can’t use q2."));
                assert!(!timeline.contains("q2 is a mutable reference to s."));
            }
            "testMove" => {
                assert!(drawn("main") && drawn("takes_and_drops"));
                let timeline = page.timeline_panel_string();
                assert!(timeline.contains("String::from moves a String into s."));
                assert!(timeline.contains("s moves into takes_and_drops."));
                assert!(timeline.contains("println! borrows a immutably until it returns."));
            }
            "ownershipFunctions" => {
                assert!(drawn("main") && drawn("takes_ownership") && drawn("makes_copy"));
                let timeline = page.timeline_panel_string();
                assert!(timeline.contains("s moves into takes_ownership."));
                assert!(timeline.contains("x is copied into makes_copy."));
                assert!(
                    timeline.contains("println! borrows some_string immutably until it returns.")
                );
                assert!(
                    timeline.contains("println! borrows some_integer immutably until it returns.")
                );
            }
            "return_shared_ref" => {
                assert!(drawn("make") && drawn("first_word") && drawn("pick") && drawn("main"));
                let timeline = page.timeline_panel_string();
                assert!(timeline.contains("Rust borrows through s immutably for s[..1]."));
                assert!(timeline.contains(
                    "The caller receives an immutable reference to s[..1]."
                ));
                assert!(timeline.contains("t moves to the caller."));
                assert!(timeline.contains("r is copied to the caller."));
                for (name, call) in [("w", "first_word"), ("p", "pick")] {
                    assert!(timeline.contains(&format!(
                        "{name} is assigned the immutable reference that {call} returns. By {call}’s signature, using {name} keeps owned borrowed."
                    )));
                }
            }
            "triple_colon_source" => assert!(page.code_panel_string().contains("a:::b")),
            _ => {}
        }
    });
}

#[test]
fn moved_pointer_and_later_assignment() {
    // q2 holds just the earlier reference to t. Its lifetime is
    // constrained by both assignments to q. Remove the two arguments
    // separately to expose each conflict without changing either loan.
    for name in ["moved_ref_state", "mutref_moved_on"] {
        let src = read_corpus(name);
        let print = r#"println!("{} {}", s, t);"#;
        assert_eq!(src.matches(print).count(), 1);
        for (args, owners) in [
            (print, "st"),
            (r#"println!("{}", s);"#, "s"),
            (r#"println!("{}", t);"#, "t"),
            ("println!();", ""),
        ] {
            let edited = src.replace(print, &format!("{args}\n    let _ = &q2;"));
            let errors = common::rustc::diagnostics(&edited).unwrap();
            assert_eq!(errors.len(), owners.len(), "{errors:?}");
            for owner in owners.chars() {
                let borrow = format!("&mut {owner}");
                let at = edited.rfind(&borrow).unwrap();
                let hit = edited.rfind(args).unwrap() + args.rfind(owner).unwrap();
                assert!(
                    errors.iter().any(|d| {
                        let spans = d["spans"].as_array().unwrap();
                        let has = |start: usize, end: usize, primary: bool| {
                            spans.iter().any(|s| {
                                s["byte_start"] == start
                                    && s["byte_end"] == end
                                    && s["is_primary"] == primary
                            })
                        };
                        let later = edited.rfind("&q2").unwrap();
                        d["code"]["code"] == "E0502"
                            && has(at, at + borrow.len(), false)
                            && has(hit, hit + 1, true)
                            && has(later, later + "&q2".len(), false)
                    }),
                    "{name} {owner} {errors:?}"
                );
            }
        }
    }
}

#[test]
fn compile_errors_are_reported_not_swallowed() {
    let err = common::plugin::render("fn f() {\n    let x: i32 = \"not a number\";\n}\n")
        .expect_err("a type error must not render");
    let msg = err.to_string();
    assert!(
        msg.contains("mismatched types"),
        "expected rustc's diagnostic, got:\n{}",
        msg
    );
}

fn same(name: &str, a: &Rustviz, b: &Rustviz) {
    assert!(
        a.code_panel_string() == b.code_panel_string(),
        "{name}: code panels differ"
    );
    assert!(
        a.timeline_panel_string() == b.timeline_panel_string(),
        "{name}: timelines differ"
    );
    assert_eq!(a.height(), b.height(), "{name}: heights differ");
    assert_eq!(a.inventory(), b.inventory(), "{name}: inventories differ");
    assert_eq!(a.notes(), b.notes(), "{name}: notices differ");
}

// Keep the original determinism and telemetry controls. Include a drawn
// function in both groups so churn in the mark identifiers is visible.
fn repeat(cases: &[&str], runs: usize) {
    for &name in cases {
        let src = read_corpus(name);
        let first = common::plugin::render(&src).unwrap();
        page::verify(&src, &first, false);
        for _ in 1..runs {
            let next = common::plugin::render(&src).unwrap();
            same(name, &first, &next);
        }
    }
}

#[test]
fn plugin_output_is_deterministic() {
    repeat(
        &[
            "str_literal_copy",
            "basic_deref3",
            "multiple_imm_borrows",
            "overlapping_borrow_regions",
            "struct_after_fn_hashes",
            "ownershipFunctions",
        ],
        6,
    );
}

#[test]
fn rv_ids_are_stable_across_runs() {
    repeat(
        &[
            "rv_element_ids",
            "basic_if12",
            "basic_match2",
            "basic_struct",
            "closure_move_multi",
            "basic_mutref3",
            "struct_after_fn_hashes",
            "testMove",
        ],
        2,
    );
}

#[test]
fn workspace_build_directories_do_not_shadow_installed_plugin() {
    let root = tempfile::tempdir().unwrap();
    let target = root.path().join("custom-target/debug");
    let build = root.path().join("custom-build/debug/deps");
    let home = root.path().join("cargo-home");
    let install = root.path().join("custom-install");
    let exe = format!("cargo-rv-plugin{}", env::consts::EXE_SUFFIX);
    for (dir, contents) in [
        (&target, "workspace debug build"),
        (&build, "workspace dependency"),
        (&home.join("bin"), "default install"),
        (&install.join("bin"), "custom install"),
    ] {
        fs::create_dir_all(dir).unwrap();
        fs::write(dir.join(&exe), contents).unwrap();
    }
    let path = env::join_paths([&target, &build, &install.join("bin")]).unwrap();
    for (explicit, expected) in [(None, &home), (Some(install.as_path()), &install)] {
        let resolved =
            common::plugin::find_installed(explicit, Some(&home), Some(&path), true).unwrap();
        let command = common::plugin::command_at(&resolved);
        assert_eq!(
            Path::new(command.get_program()),
            expected.join("bin").join(&exe).canonicalize().unwrap()
        );
    }
    assert!(common::plugin::find_installed(None, None, Some(&path), true).is_none());
}

#[test]
fn plugin_profiles_draw_the_same_page() {
    let Some(debug) = env::var_os("RV3_PROFILE_PLUGIN") else {
        return; // CI supplies the workspace debug binary after cargo build.
    };
    let debug = PathBuf::from(debug)
        .canonicalize()
        .expect("locate RV3_PROFILE_PLUGIN");
    let installed = common::plugin::installed_path();
    assert_ne!(
        debug, installed,
        "RV3_PROFILE_PLUGIN resolves to the installed plugin"
    );
    // The launcher runs a sibling driver. Check the driver too, so a
    // copied installation cannot stand in for a separate profile build.
    let driver = format!("rv-plugin-driver{}", env::consts::EXE_SUFFIX);
    let debug_driver = debug.with_file_name(&driver);
    let installed_driver = installed.with_file_name(&driver);
    assert!(
        fs::metadata(&debug_driver).unwrap().len()
            != fs::metadata(&installed_driver).unwrap().len()
            || fs::read(&debug_driver).unwrap() != fs::read(&installed_driver).unwrap(),
        "RV3_PROFILE_PLUGIN and the installed plugin use identical driver binaries"
    );
    for fixture in [
        "checked_only_join_1929",
        "checked_only_macro_residual_1929",
        "exit_break_continue_drops",
        "ownershipFunctions",
        "testMove",
        "rv3_issues/1620_same_var_assign_oneline",
    ] {
        let src = read_corpus(fixture);
        let release =
            common::plugin::render(&src).unwrap_or_else(|e| panic!("{fixture} (installed): {e}"));
        let debug = common::plugin::render_with(&src, common::plugin::command_at(&debug))
            .unwrap_or_else(|e| panic!("{fixture} (debug): {e}"));
        page::verify(&src, &release, false);
        page::verify(&src, &debug, false);
        same(fixture, &debug, &release);
    }
}

fn selected(fixture: &str) -> Vec<Function> {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    fs::create_dir(&src).unwrap();
    fs::write(
        dir.path().join("Cargo.toml"),
        "[package]\nname = \"user-code\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    )
    .unwrap();
    fs::copy(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("rust-toolchain.toml"),
        dir.path().join("rust-toolchain.toml"),
    )
    .unwrap();
    fs::write(src.join("lib.rs"), "mod selected;").unwrap();
    fs::write(src.join("selected.rs"), read_corpus(fixture)).unwrap();
    let out = common::plugin::command()
        .args(["--file", "src/selected.rs"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    serde_json::from_value(json["inventory"].clone()).unwrap()
}

#[test]
fn same_line_definitions_are_distinct_in_the_root_and_a_selected_file() {
    for (file, names) in [
        ("body_identity", &["left::take", "right::take"][..]),
        ("pattern_binding_identity", &["inspect"][..]),
    ] {
        let root = common::plugin::render(&read_corpus(file)).unwrap();
        let module = selected(file);
        assert_eq!(root.inventory().len(), names.len());
        assert_eq!(module.len(), names.len());
        for ((a, b), &name) in root.inventory().iter().zip(&module).zip(names) {
            assert_eq!(a.name, name);
            assert_eq!(b.name, format!("selected::{name}"));
            assert_eq!(a.heading, b.heading);
            let drawn = name == "left::take";
            let expected = if drawn {
                rustviz_lib::Decision::Inside
            } else {
                rustviz_lib::Decision::Outside
            };
            assert_eq!(a.decision, expected);
            assert_eq!(a.decision, b.decision);
            assert_eq!((a.drawn, b.drawn), (drawn, drawn));
        }
        if let [a, b] = &module[..] {
            assert_eq!(a.heading.first, b.heading.first);
            assert_ne!(a.heading.start, b.heading.start);
            assert_ne!(a.owner, b.owner);
        }
    }
}

/// Preserve source variants that existed only inside the old tests.
fn variants() -> Vec<(String, String, ())> {
    let mut out = Vec::new();
    let mut add = |label: &str, src: String| out.push((label.to_owned(), src, ()));

    let name = "field_write_in_arm_end_659";
    let src = read_corpus(name);
    let compact = src.replace(
        "if c {\n        o4.inner = other;\n        drop(x4);\n    }",
        "if c { o4.inner = other; drop(x4); }",
    );
    assert_ne!(compact, src);
    add("compact_field_move", compact);

    let lines = [
        "fn main() {",
        "    let x = 1;",
        "    let y = 2;",
        "    let w = [x, y];",
        "    let z: [_; 2] = w;",
        "    let s = String::from(\"[_b_] \u{E000}tspan\u{E001}\");",
        "    let t = s;",
        "    println!(\"{:?} {}\", z, t);",
        "}",
    ];
    let src = lines.join("\n") + "\n";
    add("literal_delimiters", src);

    let src = "fn main() {\n\
               \x20   let s = String::from(\"a\");\n\
               \x20   let t = String::from(\"b\");\n\
               \x20   let mut r = &t;\n\
               \x20   for n in 0..2 {\n\
               \x20       match Some(n) {\n\
               \x20           Some(_) if { r = &s; r.len() > 3 } => println!(\"{}\", r),\n\
               \x20           _ => println!(\"{}\", r),\n\
               \x20       }\n\
               \x20   }\n\
               }\n";
    add("loop_guard", src.into());

    add("or_reference", "fn main() {\n    let a = Some(String::from(\"a\"));\n    let b = Some(String::from(\"b\"));\n    let (r1, r2) = (&a, &b);\n    match (r1, r2) {\n        (Some(x), _) | (_, Some(x)) => println!(\"{}\", x),\n        _ => {}\n    }\n}\n".into());

    add("or_mutable", "fn main() {\n    let mut a = String::from(\"a\");\n    let mut b = String::from(\"b\");\n    let t = (Some(&mut a), Some(&mut b));\n    match t {\n        (Some(x), _) | (_, Some(x)) => x.push('!'),\n        _ => {}\n    }\n}\n".into());

    add(
        "if_let_guard",
        "fn main() {\n\
          \x20   let s = String::from(\"a\");\n\
          \x20   let t = String::from(\"b\");\n\
          \x20   let y = Some(1);\n\
          \x20   let q = &s;\n\
          \x20   let mut r = &t;\n\
          \x20   if let Some(_n) = y && { r = q; r.len() > 3 } {\n\
          \x20       println!(\"{}\", r);\n\
          \x20   } else {\n\
          \x20       println!(\"{}\", r);\n\
          \x20   }\n\
          }\n"
        .into(),
    );

    add(
        "if_let_in_loop",
        "fn main() {\n\
          \x20   let s = String::from(\"a\");\n\
          \x20   let t = String::from(\"b\");\n\
          \x20   let mut r = &t;\n\
          \x20   for n in 0..2 {\n\
          \x20       if let Some(_n) = Some(n) && { r = &s; r.len() > 3 } {\n\
          \x20           println!(\"{}\", r);\n\
          \x20       } else {\n\
          \x20           println!(\"{}\", r);\n\
          \x20       }\n\
          \x20   }\n\
          }\n"
        .into(),
    );

    let u = "    let s = String::from(\"s\");\n    let u = (String::from(\"b\"), String::from(\"c\"));\n";
    add("nested_or", format!("fn main() {{\n{u}    let (p, (x, _) | (_, x)) = (s, u);\n    println!(\"{{}} {{}}\", p, x);\n}}\n"));

    let cases = [
        // the expansion is a call
        "macro_rules! take { ($e:expr) => { drop($e) }; }\n\
         fn main() {\n\
         \x20   let z = String::from(\"f\");\n\
         \x20   take!(z);\n\
         }\n",
        // the expansion is a method call
        "macro_rules! len { ($e:expr) => { $e.len() }; }\n\
         fn main() {\n\
         \x20   let z = String::from(\"f\");\n\
         \x20   let n = len!(z);\n\
         }\n",
        // the expansion is a statement list with a `let`
        "macro_rules! mk { ($e:expr) => { let t = $e; drop(t); }; }\n\
         fn main() {\n\
         \x20   let z = String::from(\"f\");\n\
         \x20   mk!(z);\n\
         }\n",
    ];
    for (i, src) in cases.iter().enumerate() {
        add(&format!("macro_{i}"), (*src).to_owned());
    }

    let repointed = read_corpus("rv3_issues/1638_match_mut_ref_of_ref_var")
        .replace("let mut n = 0;", "let mut n = 0; let mut other = 0;")
        .replace("s => **s += 1,", "s => { *s = &mut other; **s += 1; }");
    assert!(repointed.contains("*s = &mut other;"));
    add("repointed", repointed);

    let fixture = "edition2024/opaque_fork_end_1884";
    let source = read_corpus(fixture);
    let compact = source.replace("route(\n            inputs,\n        )", "route(inputs)");
    assert_ne!(source, compact);
    add("compact_callback", compact);

    let src = read_corpus("edition2024/chain_block_moves_ref_1262")
        .replace("let wr = r; take(wr);", "take(r);");
    assert_ne!(src, read_corpus("edition2024/chain_block_moves_ref_1262"));
    add("same_holder", src);

    let source =
        read_corpus("edition2024/opaque_fork_end_1884").replace("let wr =", "let mut wr =");
    let compact = source.replace("route(\n            inputs,\n        )", "route(inputs)");
    assert_ne!(source, compact);
    assert_ne!(source, read_corpus(fixture));
    add("mutable_callback", source);
    add("compact_mutable_callback", compact);
    out
}

#[test]
fn embedded_variants() {
    let cases = variants();
    assert_eq!(cases.len(), 16);
    common::run("embedded", &cases, "RV_JOBS", |name, _, rv, report| {
        // An earlier reason can pre-empt a pattern refusal. Check
        // the actual occurrence in each variant, including both
        // functions with the same declaration in same_holder.
        let (_, source, _) = cases.iter().find(|(id, ..)| id == name).unwrap();
        let inventory = rv.inventory();
        let witness = |index: usize, first, last, fragment: &str| {
            let at = inventory[index].notice_site.as_ref().unwrap();
            assert_eq!((at.first, at.last), (first, last));
            assert_eq!(&source[at.start..at.end], fragment);
        };
        let reason = match name {
            "loop_guard" | "if_let_in_loop" => {
                let start = source.find("for n in 0..2").unwrap();
                let end = source.rfind("\n}").unwrap();
                let last = if name == "loop_guard" { 10 } else { 11 };
                witness(0, 5, last, &source[start..end]);
                Notice::Loop
            }
            "or_reference" => {
                witness(0, 4, 4, "(r1, r2)");
                Notice::Destructure
            }
            "or_mutable" => {
                witness(0, 6, 6, "(Some(x), _) | (_, Some(x))");
                Notice::PatternBinding
            }
            "if_let_guard" => {
                witness(0, 7, 7, "Some(_n)");
                Notice::PatternBinding
            }
            "same_holder" => {
                assert_eq!((report.bodies, report.drawn), (4, 2));
                assert_eq!(
                    inventory
                        .iter()
                        .map(|f| (f.name.as_str(), f.notice.as_ref()))
                        .collect::<Vec<_>>(),
                    [
                        ("take", None),
                        ("no_else", Some(&Notice::PatternBinding)),
                        ("with_else", Some(&Notice::PatternBinding)),
                        ("main", None)
                    ]
                );
                witness(1, 12, 12, "Some(x)");
                witness(2, 19, 19, "Some(x)");
                Notice::PatternBinding
            }
            "repointed" => {
                assert_eq!((report.bodies, report.drawn), (1, 0));
                witness(0, 5, 5, "s");
                Notice::PatternBinding
            }
            _ => Notice::Outside,
        };
        assert!(
            rv.inventory()
                .iter()
                .any(|f| f.notice.as_ref() == Some(&reason)),
            "{name}: {:?}",
            rv.inventory()
        );
        if name == "literal_delimiters" {
            let code = rv.code_panel_string();
            assert!(code.contains("[_b_] \u{e000}tspan\u{e001}"));
            assert!(!code.contains("<b_]"));
        }
        if matches!(
            name,
            "loop_guard"
                | "or_reference"
                | "or_mutable"
                | "nested_or"
                | "if_let_guard"
                | "if_let_in_loop"
        ) || name.starts_with("macro_")
        {
            assert_eq!((report.bodies, report.drawn), (1, 0));
        }
    });
}

/// The playground's and mdbook's copies of helpers.js must wrap
/// tooltips with CSS, as `rustviz-lib/src/helpers.js` does. Their old
/// `breakText` split the tooltip's HTML on spaces and cut through name
/// spans, leaking `monospace !important;">` into long tooltips.
#[test]
fn tooltip_wrapping_is_css_not_word_splitting() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    for rel in [
        "rustviz-lib/src/helpers.js",
        "playground/frontend/public/ex-assets/helpers.js",
        "mdbook-rustviz/test-book/mdbook_plugin/helpers.js",
    ] {
        let js = fs::read_to_string(root.join(rel)).unwrap();
        assert!(
            !js.contains("breakText("),
            "{} still word-splits tooltip HTML",
            rel
        );
        assert!(
            js.contains("overflow-wrap"),
            "{} doesn't wrap tooltips in CSS",
            rel
        );
    }
}

/// RustViz 1 reported every tooltip hover to Google Analytics
/// (`gtag('event', 'tooltip_hover', …)`). No copy of helpers.js may call
/// gtag or load Google's tag; hovers go only to the `rvTelemetry` hook,
/// which no page defines unless a telemetry endpoint is configured.
#[test]
fn helpers_js_has_no_google_analytics() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    for rel in [
        "rustviz-lib/src/helpers.js",
        "playground/frontend/public/ex-assets/helpers.js",
        "mdbook-rustviz/test-book/mdbook_plugin/helpers.js",
        "mdbook-rustviz/test-book/mdbook_plugin/book.js",
    ] {
        let js = fs::read_to_string(root.join(rel)).unwrap();
        for bad in ["gtag", "googletagmanager", "dataLayer"] {
            assert!(!js.contains(bad), "{} still mentions {}", rel, bad);
        }
        if rel.ends_with("helpers.js") {
            assert!(
                js.contains(
                    "window.rvTelemetry && typeof window.rvTelemetry.tooltipHover === 'function'"
                ),
                "{} lacks the guarded rvTelemetry hook",
                rel
            );
        }
    }
}

/// The playground serves its own copy of the telemetry client; it must be
/// the one mdbook-rustviz embeds (`rustviz_lib::TELEMETRY_JS`). Neither
/// helpers.js nor the CLI's HTML may load it: telemetry is off unless a
/// page is configured with an endpoint.
#[test]
fn telemetry_client_copies_match_and_are_opt_in() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let pg = fs::read_to_string(root.join("playground/frontend/public/ex-assets/rv-telemetry.js"))
        .unwrap();
    assert!(
        pg == rustviz_lib::TELEMETRY_JS,
        "playground/frontend/public/ex-assets/rv-telemetry.js differs from rustviz-lib/src/rv-telemetry.js; copy it over"
    );
    // without an endpoint the script returns before defining anything
    assert!(pg.contains(
        "if (!userCfg || typeof userCfg.endpoint !== 'string' || !userCfg.endpoint) return;"
    ));
    assert!(!rustviz_lib::HELPERS_JS.contains("RV_TELEMETRY_CONFIG"));
    for bad in ["gtag", "googletagmanager", "document.cookie"] {
        assert!(!pg.contains(bad), "rv-telemetry.js mentions {}", bad);
    }
}

#[test]
fn playground_and_library_use_the_same_helpers() {
    let copy = include_str!("../../playground/frontend/public/ex-assets/helpers.js");
    assert!(
        copy == rustviz_lib::HELPERS_JS,
        "update the playground copy of helpers.js"
    );
}
