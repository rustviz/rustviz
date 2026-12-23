//! The canonical borrow shapes, each with what the page must say (as facts)
//! and what its lines must show.

mod common;

use common::facts::{Fact::*, How::*};
use common::figures::{assert_says, page, panel_shows, states, Line, Page, Stated};

/// A page that says and shows all of this.
fn shows(src: &str, says: &[Stated], lines: &[Line]) -> Page {
    let page = page(src);
    assert_says(&page, says);
    for line in lines { assert!(panel_shows(*line, &page.timeline), "the figure must show {line:?}"); }
    page
}

/// The brackets of references: a borrow's stretch, from its row to its last use.
fn brackets(page: &Page, var: &str) -> usize {
    common::svg::rv_elements(&page.timeline).iter().filter(|e| e.kind == "bracket" && e.var.as_deref() == Some(var)
        && e.line_end.as_ref().and_then(|b| b.parse::<usize>().ok()) > e.line.as_ref().and_then(|a| a.parse::<usize>().ok())).count()
}

#[test]
fn a_reference_parameter_lasts_as_long_as_its_function() {
    let page = shows("\
fn main() {
    let x = String::from(\"hello\");
    f(&x);
    println!(\"{}\", x);
}

fn f(s: &String) {
    println!(\"{}\", *s);
}
", &[("s@L7:dot", Gets("s")), ("x@L3:dot", Borrows("x", Shared)), ("x@L3:dot", Ends("x", Shared))], &[Line::ReadOnly("x", 2, 5), Line::Usable("s", 7, 8)]);
    // No arrow from the parameter back to itself.
    assert!(!common::svg::rv_elements(&page.timeline).iter().any(|e| e.kind == "arrow" && e.var.as_deref() == Some("s") && matches!(e.to.as_deref(), Some("s" | "*s"))));
}

#[test]
fn an_immutable_borrow_leaves_its_lender_readable() {
    let page = shows("\
fn main() {
    let x = String::from(\"hello\");
    let r = &x;
    println!(\"{}\", r);
    println!(\"{}\", x);
}
", &[("x@L3:dot", Borrows("x", Shared)), ("x@L3-4:line", Lent("x", Shared)), ("r@L3:dot", Gets("r")), ("x@L4:dot", Ends("x", Shared))],
        &[Line::ReadOnly("x", 2, 6), Line::Arrow("x", "r", 3), Line::Arrow("r", "x", 4)]);
    assert_eq!(brackets(&page, "r"), 1);
}

#[test]
fn several_immutable_borrows_share_the_lender() {
    let page = shows("\
fn main() {
    let x = String::from(\"hello\");
    let y = &x;
    let z = &x;
    println!(\"{} {}\", y, z);
}
", &[("x@L3:dot", Borrows("x", Shared)), ("x@L4:dot", Borrows("x", Shared)), ("x@L4-5:line", Lent("x", Shared)), ("x@L5:dot", Ends("x", Shared))],
        &[Line::ReadOnly("x", 2, 6)]);
    assert_eq!((brackets(&page, "y"), brackets(&page, "z")), (1, 1));
}

#[test]
fn a_struct_that_isnt_mut_is_drawn_hollow_and_drops_nothing() {
    let page = shows("\
struct Rect { w: u32, h: u32 }

fn main() {
    let r = Rect { w: 30, h: 50 };
    println!(\"{} {}\", r.w, r.h);
}
", &[("r@L6:dot", Scope("r")), ("r.w@L6:dot", Scope("r.w")), ("r.h@L6:dot", Scope("r.h"))],
        &[Line::ReadOnly("r", 4, 6), Line::NoNotch("r", 6), Line::NoNotch("r.w", 6), Line::NoNotch("r.h", 6)]);
    for name in ["r", "r.w", "r.h"] { assert!(!states(&page, "", &Drops(name)), "{name} has nothing to drop"); }
}

#[test]
fn a_number_goes_out_of_scope_without_a_drop() {
    let page = shows("\
fn main() {
    let n: i32 = 5;
    let s = String::from(\"hi\");
    println!(\"{} {}\", n, s);
}
", &[("n@L5:dot", Scope("n")), ("s@L5:dot", Drops("s"))], &[Line::NoNotch("n", 5), Line::Notch("s", 5)]);
    assert!(!states(&page, "", &Drops("n")));
}

#[test]
fn a_struct_that_holds_a_reference_keeps_its_lender_borrowed() {
    let page = shows("\
struct Excerpt<'a> {
    p: &'a str,
}

fn some_function() {
    let n = String::from(\"Ok. I'm fine.\");
    let first = n.split('.').next().expect(\"...\");
    let i = Excerpt { p: first };
}

fn main() {
    some_function();
}
", &[("n@L7:dot", Borrows("n", Shared)), ("n@L7-8:line", Lent("n", Shared)), ("first@L7:dot", Gets("first")), ("i.p@L8:dot", Gets("i.p")), ("n@L8:dot", Ends("n", Shared))], &[]);
    assert!(page.timeline.contains("<rect id=\""), "the box around the struct and its fields");
}

/// The box around a struct's columns is there when the struct is the last one drawn.
#[test]
fn the_last_struct_has_its_box_too() {
    let page = page("\
struct Rectangle {
    width: u32,
    height: u32,
}

impl Rectangle {
    fn area(&self) -> u32 { self.width * self.height }
}

fn print_area(rect: &Rectangle) {
    println!(\"{}\", rect.area());
}

fn main() {
    let r = Rectangle { width: 30, height: 50 };
    print_area(&r);
    println!(\"{}\", r.width);
}
");
    assert!(page.timeline.contains("<rect id=\""));
}

#[test]
fn a_mutable_borrow_takes_its_lender_away() {
    let page = shows("\
fn main() {
    let mut x = String::from(\"hello\");
    let y = &mut x;
    y.push_str(\" world\");
    println!(\"{}\", x);
}
", &[("x@L3:dot", Borrows("x", Mutable)), ("x@L3-4:line", NoUse("x")), ("y@L3:dot", Gets("y")), ("x@L4:dot", Ends("x", Mutable))],
        &[Line::Solid("x", 2, 3), Line::Unusable("x", 3, 4), Line::Usable("x", 4, 6)]);
    assert_eq!(brackets(&page, "y"), 1);
}

/// The code panel shows a struct's fields as they are written.
#[test]
fn a_struct_definition_keeps_its_types() {
    let code = page("\
struct Foo {
    x: i32,
    y: String,
}

fn main() {
    let _y = String::from(\"bar\");
    let f = Foo { x: 5, y: _y };
    println!(\"{}\", f.x);
    println!(\"{}\", f.y);
}
").code;
    let doc = roxmltree::Document::parse(&code).unwrap();
    let text: String = doc.descendants().filter(|n| n.is_text()).filter_map(|n| n.text()).collect();
    for field in ["x: i32,", "y: String,"] { assert!(text.contains(field), "{field}"); }
}
