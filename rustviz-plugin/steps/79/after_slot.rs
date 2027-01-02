#![allow(unused)]

fn slot(n: &mut i32) -> &mut i32 {
    n
}

fn keep<'a>(first: &'a i32, second: &'a i32) -> &'a i32 {
    first
}

fn mixed(c: bool, mut a: i32, b: i32) {
    let x;
    let y;
    {
        let p = slot(&mut a);
        x = keep(&*p, &b);
        if c { y = &*p; } else { y = &b; }
    }
    let sum = *x + *y;
}

fn change(c: bool, mut a: i32, mut b: i32) {
    let x;
    let y;
    {
        let p = if c { slot(&mut a) } else { slot(&mut b) };
        x = &*p;
        y = x;
    }
    let sum = *x + *y;
}
