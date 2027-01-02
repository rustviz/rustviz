#![allow(unused)]

fn pick<'a, 'b: 'a>(first: bool, x: &'b str, y: &'a str) -> &'a str {
    if first { x } else { y }
}

fn caller(a: String, b: String) {
    let text = pick(true, a.as_str(), b.as_str());
    println!("{text}");
    let gone = a;
}

fn saved<'a>(first: bool, x: &'a str, y: &'a str) -> &'a str {
    let r = if first { x } else { y };
    r
}
