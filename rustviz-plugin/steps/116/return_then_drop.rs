#![allow(unused)]

fn check(name: String) -> &'static str {
    if name.len() > 3 { "long" } else { "short" }
}

fn same(a: &str) -> &str {
    let s = String::from("log");
    println!("{s}");
    a
}

fn either<'a>(a: &'a str, b: &'a str) -> &'a str {
    let s = String::from("log");
    println!("{s}");
    if a.len() > 3 { a } else { b }
}

fn maybe(a: &str, n: i32) -> &str {
    let s = String::from("log");
    let t = String::from("b");
    println!("{s} {t}");
    match n { 0 => a, _ => "none" }
}

fn suffix(a: &String) -> &String {
    let mut s = String::from("log");
    let t = &mut s;
    t.push('!');
    a
}
