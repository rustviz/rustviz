#![allow(unused)]

fn pick<'a>(name: &'a str, title: &str) -> &'a str {
    println!("{title}");
    name
}

fn direct(name: String, title: String, long: bool) {
    let t = title.as_str();
    let shown = if long { pick(&name, t) } else { t };
    println!("{shown}");
}

fn reversed(name: String, title: String, long: bool) {
    let t = title.as_str();
    let shown = if long { t } else { pick(&name, t) };
    println!("{shown}");
}

fn typed(name: String, title: String, long: bool) {
    let t = title.as_str();
    let shown: &str = if long { pick(&name, t) } else { t };
    println!("{shown}");
}

fn local(title: String, n: i32) {
    let t = title.as_str();
    let shown;
    shown = match n {
        0 => pick("Ada", t),
        1 => t,
        _ => "guest",
    };
    println!("{shown}");
}

fn nested(name: String, title: String, long: bool, short: bool) {
    let t = title.as_str();
    let shown = if short {
        "guest"
    } else if long {
        pick(&name, t)
    } else {
        t
    };
    println!("{shown}");
}
