#![allow(unused)]

fn shared(s: &String) -> &String { s }

fn from_mutable(s: &mut String) {
    let r = shared(s);
}

fn escapes(s: &mut String) -> &String { s }

fn together<'a>(x: &'a mut String, y: &'a String) {}

fn read(s: &String) {}

fn across(yes: bool, s: String) {
    let r = &s;
    if yes {
        read(r);
    }
}

fn ends_here(s: &mut String) {
    read(s);
    s.push_str("!");
}
