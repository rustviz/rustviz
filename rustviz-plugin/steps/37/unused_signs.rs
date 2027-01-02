#![allow(unused)]

fn text() -> &'static str { "text" }
fn keep(x: &'static str) -> &'static str { x }
fn pass(s: &str) -> &str { s }

fn signs(s: String) {
    keep("one");
    text();
    keep(text());
    s.as_str();
    pass(s.as_str());
    let p = &s;
    pass(p);
}
