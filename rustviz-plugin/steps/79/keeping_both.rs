#![allow(unused)]

fn keep<'a>(first: &'a i32, second: &'a i32) -> &'a i32 {
    first
}

fn use_both(a: i32, b: i32, c: i32, change: bool) {
    let mut r = &a;
    let s = keep(r, &b);
    if change {
        r = &c;
    }
    println!("{s}");
    println!("{r}");
}
