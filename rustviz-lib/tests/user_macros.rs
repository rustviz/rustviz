//! User macros that use a variable. Each use inside the macro must be told
//! on the line that calls it. A
//! closure or `async` block the macro itself makes has no lines on the page:
//! what it takes is told, and a note says that what it does isn't.
//!
//! The expected uses are the operations on the variable in rustc's MIR
//! (`-Zdump-mir=built`) of each program, not what the plugin printed.

mod common;

use common::facts::{Fact, Fact::*, How::*};
use common::figures::{page_of, states};
use rustviz_lib::{error_kind, ErrorKind, Rustviz};

fn render(src: &str) -> Result<Rustviz, String> {
    std::env::set_var("RV_RUNNER", "local");
    std::env::set_var("RV_CLAIMS", "1");
    common::use_render_cache();
    Rustviz::new(src).map_err(|e| {
        assert_eq!(error_kind(e.as_ref()), ErrorKind::Unsupported, "{src}\n{e}");
        e.to_string()
    })
}

/// (macro, lines of `main`, the call's line in the file, what is told of a variable there)
type Drawn = (&'static str, &'static str, usize, &'static [(&'static str, Fact)]);

const DRAWN: &[Drawn] = &[
    // move
    ("($e:expr) => { drop($e) };", "let s = String::from(\"a\");\nact!(s);", 4, &[("s", Moves("s", ""))]),
    // &, then &mut
    ("($e:expr) => { println!(\"{}\", $e.len()); $e.push('b'); };", "let mut s = String::from(\"a\");\nact!(s);\nprintln!(\"{s}\");", 4,
        &[("s", Borrows("s", Shared)), ("s", Borrows("s", Mutable))]),
    // move out of each, then a new value into each
    ("($a:ident, $b:ident) => { let t = $a; $a = $b; $b = t; };",
        "let mut a = String::from(\"a\");\nlet mut b = String::from(\"b\");\nact!(a, b);\nprintln!(\"{a}{b}\");", 5,
        &[("a", Moves("a", "")), ("a", Gets("a")), ("b", Moves("b", "")), ("b", Gets("b"))]),
    // a move on one path only
    ("($c:expr, $e:expr) => { if $c { drop($e); } };", "let s = String::from(\"a\");\nlet on = s.len() > 3;\nact!(on, s);", 5,
        &[("on", Copies("on", "")), ("s", Sometimes(&Moves("s", "")))]),
    // a borrow by a variable only the macro names
    ("($e:expr) => { let q = &mut $e; q.push('c'); };", "let mut s = String::from(\"a\");\nact!(s);\nprintln!(\"{s}\");", 4, &[("s", Borrows("s", Mutable))]),
    // a macro in the macro
    ("(@in $e:expr) => { $e.push('a') }; ($e:expr) => { act!(@in $e); drop($e.len()); };", "let mut s = String::from(\"a\");\nact!(s);\nprintln!(\"{s}\");", 4,
        &[("s", Borrows("s", Mutable)), ("s", Borrows("s", Shared))]),
    // a closure the caller writes: its body is the caller's line
    ("($f:expr) => { let mut g = $f; g(); };", "let mut s = String::from(\"a\");\nact!(|| s.push('b'));\nprintln!(\"{s}\");", 4,
        &[("s", Borrows("s", Mutable))]),
    // a closure of the macro's that captures only the macro's own variable
    ("($e:expr) => { let t = $e.len(); let g = || t + 1; drop(g()); };", "let s = String::from(\"a\");\nact!(s);\nprintln!(\"{s}\");", 4,
        &[("s", Borrows("s", Shared))]),
];

#[test]
fn every_use_in_a_user_macro_is_stated() {
    for (rules, body, line, uses) in DRAWN {
        let src = format!("macro_rules! act {{ {rules} }}\nfn main() {{\n{body}\n}}\n");
        let rv = render(&src).unwrap_or_else(|e| panic!("{src}\n{e}"));
        assert!(!rv.notes().iter().any(|n| n.contains("isn't complete")), "{src}\n{:?}", rv.notes());
        let page = page_of(&rv);
        for (var, fact) in *uses {
            assert!(states(&page, &format!("{var}@L{line}:dot"), fact), "{src}\n{var} on L{line} doesn't say {fact:?}");
        }
    }
}

#[test]
fn a_closure_a_user_macro_makes_has_a_note() {
    let whole = |rules: &str, call: &str| format!("macro_rules! act {{ {rules} }}\nfn main() {{\nlet mut s = String::from(\"a\");\ns.push('z');\n{call}\n}}\n");
    let cases: Vec<(String, Fact)> = vec![
        (whole("($e:expr) => { let f = || $e.len(); drop(f()); };", "act!(s);"), Borrows("s", Shared)),
        // It borrows s mutably, though its first use only reads.
        (whole("($e:expr) => { let mut f = || { drop($e.len()); $e.push('b') }; f(); };", "act!(s);"), Borrows("s", Mutable)),
        // Changes and reads s, which it owns.
        (whole("($e:expr) => { let mut f = move || { $e.push('b'); $e.len() }; drop(f()); };", "act!(s);"), Moves("s", "")),
        (whole("($e:expr) => { drop([1, 2].iter().filter(|n| **n > $e.len()).count()); };", "act!(s);"), Borrows("s", Shared)),
        (whole("($e:expr) => { let g = async move { drop($e.len()); }; drop(g); };", "act!(s);"), Moves("s", "")),
        (whole("(@in $e:expr) => { let f = || $e.len(); drop(f()); }; ($e:expr) => { act!(@in $e); };", "act!(s);"), Borrows("s", Shared)),
        // The macro names the variable itself.
        ("fn main() {\nlet mut s = String::from(\"a\");\ns.push('z');\nmacro_rules! act { () => { let f = || s.len(); drop(f()); }; }\nact!();\n}\n".into(), Borrows("s", Shared)),
    ];
    for (src, takes) in cases {
        let rv = render(&src).unwrap_or_else(|e| panic!("{src}\n{e}"));
        let note = "RustViz doesn't draw what the closure or `async` block that `act!` makes on line 5 does with `s`.";
        assert_eq!(rv.notes().iter().filter(|n| *n == note).count(), 1, "{src}\n{:?}", rv.notes());
        assert!(states(&page_of(&rv), "s@L5:dot", &takes), "{src}\ns on L5 doesn't say {takes:?}");
    }
    // One the reader writes has its lines, wherever it is handed.
    let rv = render(&whole("($e:expr) => { let f = $e; drop(f()); };", "act!(|| s.len());")).unwrap();
    assert!(!rv.notes().iter().any(|n| n.contains("closure")), "{:?}", rv.notes());
}

/// A function that a macro writes has its code in the macro: the page has no
/// place for it and says so. One handed to a macro is drawn.
#[test]
fn a_function_a_macro_writes_is_named_below_the_page() {
    let notes = |src: &str| { let mut n = render(src).unwrap().notes().to_vec(); n.retain(|n| n.contains("written by a macro")); n };
    let of = |make: &str| format!("macro_rules! make {{ {make} }}\nstruct S {{ x: String }}\n");
    let main = "fn main() {\nlet s = S { x: String::from(\"a\") };\nprintln!(\"{}\", s.x);\n}\n";
    assert_eq!(notes(&(of("($n:ident) => { #[allow(dead_code)] fn $n(s: String) -> usize { s.len() } };") + "make!(size);\n" + main)),
        ["`size` is written by a macro, so RustViz doesn't draw it."]);
    assert_eq!(notes(&(of("() => { #[allow(dead_code)] fn get(&self) -> &String { &self.x } #[allow(dead_code)] fn len(&self) -> usize { self.x.len() } };") + "impl S { make!(); }\n" + main)),
        ["`S::get` and `S::len` are written by a macro, so RustViz doesn't draw them."]);
    assert_eq!(notes(&(of("($i:item) => { $i };") + "make!(#[allow(dead_code)] fn size(s: String) -> usize { s.len() });\n" + main)), [""; 0]);
    assert_eq!(notes(&format!("#[derive(Debug, Clone)]\nstruct S {{ x: String }}\n{main}")), [""; 0]);
}
