//! The ten original borrow and field examples. This lesson cannot
//! explain a reference, a projection, a struct or a formatting macro.
//! Each such function needs a notice. A simple caller can still appear.
mod common;

#[test]
fn borrow_examples_are_accounted_for() {
    let cases = [
        (
            "parameter",
            "\
fn main() {
    let x = String::from(\"hello\");
    f(&x);
    println!(\"{}\", x);
}

fn f(s: &String) {
    println!(\"{}\", *s);
}
",
        ),
        (
            "shared",
            "\
fn main() {
    let x = String::from(\"hello\");
    let r = &x;
    println!(\"{}\", r);
    println!(\"{}\", x);
}
",
        ),
        (
            "two_shared",
            "\
fn main() {
    let x = String::from(\"hello\");
    let y = &x;
    let z = &x;
    println!(\"{} {}\", y, z);
}
",
        ),
        (
            "structure",
            "\
struct Rect { w: u32, h: u32 }

fn main() {
    let r = Rect { w: 30, h: 50 };
    println!(\"{} {}\", r.w, r.h);
}
",
        ),
        (
            "print_scalars",
            "\
fn main() {
    let n: i32 = 5;
    let s = String::from(\"hi\");
    println!(\"{} {}\", n, s);
}
",
        ),
        (
            "field_reference",
            "\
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
",
        ),
        (
            "method",
            "\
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
}
",
        ),
        (
            "mutable",
            "\
fn main() {
    let mut x = String::from(\"hello\");
    let y = &mut x;
    y.push_str(\" world\");
    println!(\"{}\", x);
}
",
        ),
        (
            "fields",
            "\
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
",
        ),
        (
            "dimensions",
            "\
struct Foo {
    x: i32,
    y: String,
}

fn main() {
    let f = Foo { x: 5, y: String::from(\"bar\") };
    println!(\"{} {}\", f.x, f.y);
}
",
        ),
    ]
    .map(|(name, src)| (name.to_owned(), src.to_owned(), ()));
    common::run("borrow", &cases, "RV_JOBS", |case, _, page, report| {
        assert_eq!(report.author, 0);
        assert_eq!(page.notes().len(), 1);
        assert!(page
            .inventory()
            .iter()
            .any(|f| f.notice == Some(rustviz_lib::Notice::Outside)));
        for f in page.inventory() {
            let caller = case == "field_reference" && f.name == "main";
            assert_eq!(f.drawn, caller, "{f:?}");
            if !caller {
                assert_eq!(f.decision, rustviz_lib::Decision::Outside);
            }
        }
        assert_eq!(report.drawn, usize::from(case == "field_reference"));
    });
}
