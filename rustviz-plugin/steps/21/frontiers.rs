#![allow(unused)]
fn take(s: String) {}
fn pause() {}

fn edge(c: bool, x: String) {
    if c {
        pause()
    } else {
        take(x)
    }
    ()
}

fn inner(a: bool, b: bool, x: String, y: String) {
    if a {
        if b { take(x) } else { pause() }
    } else {
        take(y)
    }
    ()
}

fn final_arm(c: bool, x: String, y: String) {
    if c {
        let t = x;
        take(y)
    } else {
        pause()
    }
}
