#![allow(unused)]

fn same(c: bool, mut x: i32) {
    let r = &x;
    if c {
        x = *r;
    }
    x = 0;
}

fn update(c: bool, mut x: i32, k: i32) {
    let p = &mut x;
    if c {
        *p /= k;
    }
    x = 1;
}

fn fill(c: bool, mut bag: Option<String>, text: String) {
    let p = &mut bag;
    if c {
        *p = Some(text);
    } else {
        *p = None;
    }
}

fn replace(c: bool, mut n: String, s: String) {
    let p = &mut n;
    if c {
        *p = s;
    }
    let value = n;
}

fn hold(c: bool, mut s: String) {
    if c {
        let after: &mut String = {
            let r = &mut s;
            let t = String::new();
            r
        };
        *after = String::new();
    }
}
