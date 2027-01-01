//! The ten original borrow and field examples. A whole Rectangle
//! can be made and borrowed. Its area can be printed by the caller.
//! Reading fields in the method still requires a notice there.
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
        use rustviz_lib::Notice::Outside;
        let (drawn, notice): (&[&str], _) = match case {
            "method" => (&["print_area", "main"], Some(Outside)),
            "parameter" | "field_reference" => (&["main"], Some(Outside)),
            "shared" | "two_shared" | "print_scalars" | "mutable" => (&["main"], None),
            "structure" | "fields" | "dimensions" => (&[], Some(Outside)),
            _ => panic!("unexpected example {case}"),
        };
        let omitted = usize::from(notice.is_some());
        assert_eq!(page.notes().len(), omitted);
        assert_eq!(page.inventory().len(), drawn.len() + omitted);
        assert_eq!(report.drawn, drawn.len());
        for f in page.inventory() {
            if drawn.contains(&f.name.as_str()) {
                assert!(f.drawn && f.notice.is_none(), "{f:?}");
            } else {
                assert!(!f.drawn, "{f:?}");
                assert_eq!(f.decision, rustviz_lib::Decision::Outside);
                assert_eq!(f.notice, notice);
            }
        }
        let panel = page.timeline_panel_string();
        if case == "method" {
            let functions = page.inventory();
            assert_eq!(functions[0].name, "Rectangle::area");
            // The method body stops at the arithmetic on fields.
            // Its caller can still use the shared receiver in println!.
            assert_eq!(functions[0].notice, Some(rustviz_lib::Notice::Outside));
            assert_eq!(functions[1].name, "print_area");
            assert!(functions[1].drawn);
            assert!(panel.contains("rect is copied into area."));
            assert!(!panel.contains("println! borrows rect"));
            assert!(panel.contains("r now holds a Rectangle."));
            assert!(panel.contains("print_area borrows r immutably until it returns."));
            assert!(!panel.contains("data-rv-drop="));
        }
        for variable in match case {
            "shared" => &["r", "x"][..],
            "mutable" => &["x"],
            "two_shared" => &["y", "z"],
            "parameter" => &["x"],
            "print_scalars" => &["n", "s"],
            _ => &[],
        } {
            assert!(
                panel.contains(&format!(
                    "println! borrows {variable} immutably until it returns."
                )),
                "{case} {variable}"
            );
        }
    });
}
