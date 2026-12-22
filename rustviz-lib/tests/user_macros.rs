//! User macros that use a variable, with the default (V2) text. Each use
//! inside the macro must be in the captions on the line that calls it. The one
//! shape where a use would go unsaid, a closure or `async` block the macro
//! itself makes, is refused.
//!
//! The expected uses are the operations on the variable in rustc's MIR
//! (`-Zdump-mir=built`) of each program, not what the plugin printed.

use rustviz_lib::{error_kind, ErrorKind, Rustviz};

/// The captions of `var`'s dots and calls on `line`.
fn said(timeline: &str, line: usize, var: &str) -> String {
    let doc = roxmltree::Document::parse(timeline).unwrap();
    doc.descendants()
        .filter(|n| n.attribute("data-rv-line") == Some(line.to_string().as_str())
            && matches!(n.attribute("data-rv-kind"), Some("dot" | "call"))
            && n.attribute("data-rv-var").is_some_and(|v| v.split('@').next() == Some(var)))
        .filter_map(|n| n.attribute("data-tooltip-text"))
        .collect::<Vec<_>>().join(" ")
}

fn render(src: &str) -> Result<Rustviz, String> {
    std::env::set_var("RV_RUNNER", "local");
    std::env::remove_var("RV3_TOOLTIP_V2");
    Rustviz::new(src).map_err(|e| {
        assert_eq!(error_kind(e.as_ref()), ErrorKind::Unsupported, "{src}\n{e}");
        e.to_string()
    })
}

/// (macro, lines of `main`, the call's line in the file, [(variable, words its captions need)])
type Drawn = (&'static str, &'static str, usize, &'static [(&'static str, &'static [&'static str])]);

const DRAWN: &[Drawn] = &[
    // move
    ("($e:expr) => { drop($e) };", "let s = String::from(\"a\");\nact!(s);", 4, &[("s", &["moved"])]),
    // &, then &mut
    ("($e:expr) => { println!(\"{}\", $e.len()); $e.push('b'); };", "let mut s = String::from(\"a\");\nact!(s);\nprintln!(\"{s}\");", 4,
        &[("s", &["len borrows s immutably", "borrows s mutably"])]),
    // move out of each, then a new value into each
    ("($a:ident, $b:ident) => { let t = $a; $a = $b; $b = t; };",
        "let mut a = String::from(\"a\");\nlet mut b = String::from(\"b\");\nact!(a, b);\nprintln!(\"{a}{b}\");", 5,
        &[("a", &["moves a", "owns a String again"]), ("b", &["moves b", "owns a String again"])]),
    // a move on one path only
    ("($c:expr, $e:expr) => { if $c { drop($e); } };", "let s = String::from(\"a\");\nlet on = s.len() > 3;\nact!(on, s);", 5,
        &[("on", &["copies the value in on"]), ("s", &["When on is true", "moved"])]),
    // a borrow by a variable only the macro names
    ("($e:expr) => { let q = &mut $e; q.push('c'); };", "let mut s = String::from(\"a\");\nact!(s);\nprintln!(\"{s}\");", 4, &[("s", &["borrows s mutably"])]),
    // a macro in the macro
    ("(@in $e:expr) => { $e.push('a') }; ($e:expr) => { act!(@in $e); drop($e.len()); };", "let mut s = String::from(\"a\");\nact!(s);\nprintln!(\"{s}\");", 4,
        &[("s", &["borrows s mutably", "immutable borrow of s"])]),
    // a closure the caller writes: its body is the caller's line
    ("($f:expr) => { let mut g = $f; g(); };", "let mut s = String::from(\"a\");\nact!(|| s.push('b'));\nprintln!(\"{s}\");", 4,
        &[("s", &["mutable borrow", "Inside the closure, push borrows the captured s mutably"])]),
    // a closure of the macro's that captures only the macro's own variable
    ("($e:expr) => { let t = $e.len(); let g = || t + 1; drop(g()); };", "let s = String::from(\"a\");\nact!(s);\nprintln!(\"{s}\");", 4,
        &[("s", &["len borrows s immutably"])]),
];

#[test]
fn every_use_in_a_user_macro_is_stated() {
    for (rules, body, line, uses) in DRAWN {
        let src = format!("macro_rules! act {{ {rules} }}\nfn main() {{\n{body}\n}}\n");
        let rv = render(&src).unwrap_or_else(|e| panic!("{src}\n{e}"));
        assert!(rv.warnings().is_empty(), "{src}\n{:?}", rv.warnings());
        let timeline = rv.timeline_panel_string();
        for (var, words) in *uses {
            let said = said(&timeline, *line, var);
            for w in *words { assert!(said.contains(w), "{src}\n{var} on L{line}: no {w:?} in {said:?}") }
        }
    }
}

#[test]
fn a_closure_a_user_macro_makes_is_refused() {
    let whole = |rules: &str, call: &str| format!("macro_rules! act {{ {rules} }}\nfn main() {{\nlet mut s = String::from(\"a\");\ns.push('z');\n{call}\n}}\n");
    let mut cases = vec![
        whole("($e:expr) => { let f = || $e.len(); drop(f()); };", "act!(s);"),
        // Changes and reads s; the figure would only say that s moves.
        whole("($e:expr) => { let mut f = move || { $e.push('b'); $e.len() }; drop(f()); };", "act!(s);"),
        whole("($e:expr) => { drop([1, 2].iter().filter(|n| **n > $e.len()).count()); };", "act!(s);"),
        whole("($e:expr) => { let g = async move { drop($e.len()); }; drop(g); };", "act!(s);"),
        whole("(@in $e:expr) => { let f = || $e.len(); drop(f()); }; ($e:expr) => { act!(@in $e); };", "act!(s);"),
    ];
    // The macro names the variable itself.
    cases.push("fn main() {\nlet mut s = String::from(\"a\");\ns.push('z');\nmacro_rules! act { () => { let f = || s.len(); drop(f()); }; }\nact!();\n}\n".into());
    for src in cases {
        let Err(said) = render(&src) else { panic!("draws a figure that leaves out what the closure does with s:\n{src}") };
        assert_eq!(said, "RustViz can't visualize this program yet: a closure or `async` block made by a user-defined macro that uses a variable \
            (`s`, line 5) isn't supported yet (the use inside `act!` isn't visualized).", "{src}");
    }
}
