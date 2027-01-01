#![allow(unused)]

fn local(c: bool, mut n: i32) {
    let p = &mut n;
    if c {
        match p { _ => () }
    }
    n += 1;
}

fn after_move(c: bool, mut n: i32) {
    let p = &mut n;
    let q = p;
    if c {
        match p { _ => () }
    }
    n += 1;
}

fn after_test(c: bool, mut n: i32) {
    let p = &mut n;
    if c {
        let q = p;
    }
    match p { _ => () }
    n += 1;
}

fn partly_installed(c: bool, mut n: i32) {
    let p;
    if c {
        p = &mut n;
    }
    match p { _ => () }
    n += 1;
}

fn uninstalled(c: bool, mut n: i32) {
    let p;
    match p { _ => () }
    if c {
        p = &mut n;
    }
    n += 1;
}
