#![allow(unused)]

fn siblings(mut x: i32) {
    let r = &x;
    let q = r;
    let s = r;
    let first = q;
    r;
    let last = s;
    x += 1;
}

fn separate(mut x: String) {
    let r = &x;
    let s = &x;
    let a = r;
    let b = s;
    let taken = x;
}

fn same_row(mut n: u8) {
    let r = &n; let q = r; n = 2;
}

fn immutable(n: i32) {
    let r: &i32 = &n;
    let copy = n;
    let q: &i32 = r;
}

fn layers(x: String, y: String) {
    let r = &x;
    let q: &String = {
        let z = y;
        r
    };
}
