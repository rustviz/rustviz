#![allow(unused)]

fn start(n: u8, clear: bool, text: String) -> String {
    let mut s: String;
    match n {
        0 => { s = String::new(); }
        1 => { s = text; }
        _ => { s = String::from("Hello"); }
    }
    if clear {
        s = String::new();
    }
    s
}

fn exclaim(s: &mut String) {
    s.push_str("!");
}

fn message(n: u8, clear: bool, text: String) -> String {
    let mut line = start(n, clear, text);
    exclaim(&mut line);
    line
}
