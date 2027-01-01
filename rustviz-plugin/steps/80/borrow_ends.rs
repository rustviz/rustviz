#![allow(unused)]

fn present(s: &String) -> bool {
    !s.is_empty()
}

fn show(s: &String, ok: bool) {}

fn last_read(c: bool, mut s: String) {
    let title = &s;
    let ready = c || present(title);
    s = String::new();
}

fn wait_for_call(c: bool, mut s: String) {
    show(&s, c && {
        let empty = s.is_empty();
        empty
    });
    s = String::new();
}

fn in_then(c: bool, mut s: String) {
    let title = &s;
    if c && !s.is_empty() {
        present(title);
    } else {
        s = String::new();
    }
}

fn in_else(c: bool, mut s: String) {
    let title = &s;
    if c || !s.is_empty() {
        s = String::new();
    } else {
        present(title);
    }
}
