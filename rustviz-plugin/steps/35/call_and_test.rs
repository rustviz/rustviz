#![allow(unused)]
fn ready(s: &String) -> bool { true }
fn take(s: String) {}

fn grouped(mut s: String) {
    if (ready(&s)
    ) {
        take(s);
    }
}

fn again(mut s: String) {
    let r = &s;
    if (ready(r)
    ) {
        ready(r);
    } else {
        take(s);
    }
}
