#![allow(unused)]
fn shared(c: bool, mut a: i32, mut b: i32) {
    let p = if c {
        let x = &mut a;
        &*x
    } else {
        let y = &mut b;
        &*y
    };
    match p { _ => () }
    a = 5;
}

fn both(c: bool, mut a: i32) {
    let p;
    {
        let x = &mut a;
        p = &mut *x;
    }
    if c {
        *p = 1;
    } else {
        match p { _ => () }
    }
    a = 5;
}

fn step(mut a: i32) {
    let p;
    {
        let x = &mut a;
        p = &*x;
    }
    match p { _ => () }
    a = 5;
}
