#![allow(unused)]
fn show(s: &String) {}
fn take(s: String) {}

fn can_take(c: bool, s: String) {
    if c {
        show(&s);
    }
    take(s);
}

fn cannot_take(c: bool, s: String) {
    if c {
        show(&s);
    } else {
        take(s);
    }
}
