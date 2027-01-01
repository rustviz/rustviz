#![allow(unused)]

fn send(x: Option<String>) {}

fn send_on(left: bool, old: Option<String>, name: String) {
    send(if left { Some(name) } else { old });
    send(None);
}

fn replacement(c: bool, mut x: Option<String>, s: String) {
    if c { send(x); }
    x = Some(s);
    send(x);
}

fn tuple(c: bool, mut x: (String, String), a: String, b: String) {
    if c { let old = x; }
    x = (a, b);
}

fn later(c: bool, mut x: Option<String>, s: String) {
    x = if c {
        let t = String::from("another");
        Some(s)
    } else {
        None
    };
    send(x);
}

fn direct(c: bool, a: String, b: String) {
    let answer = if c { Some(a) } else { Some(b) };
    send(answer);
}

fn wait(c: bool, x: String) {
    let answer;
    answer = if c { Some(x) } else { None };
    send(answer);
}
