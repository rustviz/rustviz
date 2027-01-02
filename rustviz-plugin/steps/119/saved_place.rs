#![allow(unused)]

fn pick<'a>(x: &'a str, y: &str) -> &'a str {
    x
}

fn both(name: String, title: String, c: bool, d: bool) {
    let t = title.as_str();
    let s = name.as_str();
    let shown = pick(if c { s } else { t }, if d { s } else { t });
    println!("{shown}");
}

fn wait(x: &str, y: &str, n: i32) {}

fn quiet(title: String, c: bool, d: bool) {
    let t = title.as_str();
    wait(if c { "Hi" } else { t }, if d { "Dr" } else { t }, {
        let n = 1;
        n
    });
}

fn earlier(name: String, title: String, c: bool) {
    let t = title.as_str();
    let s = name.as_str();
    wait(if c { s } else { t }, t, {
        let n = 1;
        n
    });
}

fn many_rows(name: String, title: String, c: bool, d: bool) {
    let t = title.as_str();
    let s = name.as_str();
    wait(if c {
        let n = 1;
        s
    } else { t }, match d {
        true => "Dr",
        false => t,
    }, {
        let n = 1;
        n
    });
}
