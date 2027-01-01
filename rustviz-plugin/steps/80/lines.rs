#![allow(unused)]

fn keep(s: String) -> bool {
    s.len() > 1
}

fn read(s: &String) {}

fn optional(c: bool, mut s: String) {
    let ok =
        c
        && keep(s);

    s = String::new();
    read(&s);
}

fn after_test(c: bool, mut s: String) {
    if c
        || keep(s)
    {
        s = String::new();
    } else {
        s = String::new();
    }
    read(&s);
}

fn given_on_the_right(c: bool) {
    let name: String;
    if c && {
        name = String::new();
        true
    } {
        read(&name);
    }
}

fn with_a_break(c: bool, s: String) {
    let ok = c || {
        true
    };
}

fn quiet(c: bool, a: i32) {
    let ok = c
        && (a > 0
            || a == -1);
}
