#![allow(unused)]

type Text = String;

fn two(mut s: String) {
    String::as_str(&s);
    let a = String::as_str(&s);
    let b = s.as_str();
    println!("{a} {b}");
    s = String::new();
}

fn different_path(s: &Text) -> &str {
    Text::r#as_str(s)
}

fn borrowed_once(s: String) {
    let r = (&s).as_str();
    let q = r;
}
