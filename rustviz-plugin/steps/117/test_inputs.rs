#![allow(unused)]

fn yes(n: i32) -> bool { n > 0 }

fn ask(x: &Option<String>) -> bool {
    true
}

fn tag(s: String) -> Option<String> { Some(s) }

fn scalar(mut a: bool) {
    let p = &mut a;
    if let true =
        a
    {
        yes(1);
    }
}

fn pointed(x: &mut i32) {
    let q = &mut *x;
    if let 0 = *x {
        yes(0);
    }
}

fn calculated(mut a: i32) {
    let p = &mut a;
    if a > 2 {
        yes(a);
    }
}

fn returned(mut n: i32, word: String) {
    let p = &mut n;
    if yes(n) {
        if let None = tag(word) {
            yes(n);
        }
    }
}

fn borrowed(mut a: Option<String>) {
    let p = &mut a;
    if ask(&a) {
        yes(1);
    }
}

fn goes_on(mut a: Option<String>) {
    let p = &a;
    match a {
        None => { ask(p); }
        _ => { yes(2); }
    }
}
