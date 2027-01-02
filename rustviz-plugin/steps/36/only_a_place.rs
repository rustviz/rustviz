#![allow(unused)]
fn set(p: &mut i32) {
    *p = 1;
}

fn name(p: &mut i32) {
    match p {
        _ => ()
    }
}

fn use_it(c: bool, p: &mut i32) {
    if c {
        match p { _ => () }
    } else {
        set(p);
    }
}

fn after(c: bool, p: &mut i32) {
    if c {
        set(p);
    }
    match p { _ => () }
}
