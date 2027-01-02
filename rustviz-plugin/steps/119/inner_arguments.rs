#![allow(unused)]

fn pick<'a>(name: &'a str, title: &str) -> &'a str {
    name
}

fn longest<'a>(x: &'a str, y: &'a str) -> &'a str {
    if x.len() > y.len() { x } else { y }
}

fn show(x: &str) {}

fn show2(x: &str, y: &str) {}

fn first(name: String, title: String, c: bool) {
    let s = name.as_str();
    let t = title.as_str();
    show(pick(if c { s } else { t }, s));
}

fn last(mut name: String, title: String, n: i32) {
    let s = name.as_str();
    let t = title.as_str();
    show2(s, longest(t, pick(match n {
        0 => {
            let count = 1;
            "Hello"
        }
        _ => t,
    }, t)));
    println!("{name} {title}");
}

fn incoming(mut note: String, long: bool) {
    note.push_str(pick(if long {
        let n = note.len();
        println!("{n}");
        " tomorrow"
    } else {
        " soon"
    }, "today"));
    println!("{note}");
}

fn twice(name: String, title: String, c: bool, d: bool) {
    let s = name.as_str();
    let t = title.as_str();
    let q = pick(longest(
        if c { pick(s, t) } else { t },
        if d { pick(s, t) } else { t },
    ), t);
    show(q);
}

fn number(x: i32) -> i32 { x }

fn read(s: &str, n: i32) {}

fn count(title: String, n: i32, c: bool) {
    read(&title, number(if c { n } else { 4 }));
}
