#![allow(unused)]

fn pay(n: i32) {}

fn number(a: &mut i32) {
    match a {
        &mut 0 => (),
        &mut v => pay(v),
    }
}

fn explicit(p: &Option<i32>) {
    if let &Some(t) = p {
        pay(t);
    }
}

fn complete(mut a: Option<String>) {
    let p = &a;
    match p {
        Some(_) => (),
        None => (),
    }
    a = None;
}

fn open(mut a: Option<String>) {
    let p = &mut a;
    if let Some(_) = p {}
    a = None;
}

fn two(mut a: Option<String>, b: bool) {
    let q = &mut a;
    if b {
        match q {
            Some(_) => (),
            None => (),
        }
    }
    a = None;
}

fn use_in_one(mut a: Option<String>, b: bool) {
    let q = &mut a;
    if b {
        match q {
            Some(t) => t.clear(),
            None => (),
        }
    }
    a = None;
}
