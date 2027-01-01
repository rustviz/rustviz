#![allow(unused)]
fn mixed(c: bool, mut a: i32, b: i32) {
    let x;
    let y;
    {
        let p = &mut a;
        x = &*p;
        if c { y = &*p; } else { y = &b; }
    }
    let sum = *x + *y;
}

fn copy(c: bool, mut a: i32, b: i32) {
    let x;
    let y;
    {
        let p = &mut a;
        x = &*p;
        if c { y = x; } else { y = &b; }
    }
    let sum = *x + *y;
}

fn swap(c: bool, mut a: i32, b: i32) {
    let x;
    let y;
    {
        let p = &mut a;
        if c {
            x = &*p;
            y = &b;
        } else {
            x = &b;
            y = &*p;
        }
    }
    let sum = *x + *y;
}

fn change(c: bool, mut a: i32, mut b: i32) {
    let x;
    let y;
    {
        let p = if c { &mut a } else { &mut b };
        x = &*p;
        y = x;
    }
    let sum = *x + *y;
}

fn overlap(c: bool, d: bool, mut a: i32, mut b: i32, t: i32) {
    let x;
    let y;
    {
        let p = if c { &mut a } else { &mut b };
        x = &*p;
        if d { y = &*p; } else { y = &t; }
    }
    let sum = *x + *y;
}

fn vary(c: bool, d: bool, mut a: i32, t: i32) {
    let x;
    let y;
    {
        let p = &mut a;
        if c { x = &*p; } else { x = &t; }
        if d { y = &*p; } else { y = &t; }
    }
    let sum = *x + *y;
}

fn given(c: bool, mut a: i32, b: i32) {
    let x;
    let y;
    {
        let p = &mut a;
        x = &*p;
        if c { y = &*p; } else { y = &b; }
    }
    match x { _ => {} }
    let n = *y;
}
