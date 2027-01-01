#![allow(unused)]

fn append(mut v: Vec<usize>, n: usize) {
    let r = &mut v; r.push(n);
}

fn read(a: &i32, b: &i32, c: &i32) {}

fn siblings(mut x: i32, y: i32) {
    let r = &mut x;
    let a = &*r;
    let b = &y;
    let c = &*r;
    read(a, b, c);
}

fn across(mut x: i32) {
    let p = &mut x;
    let last: &mut i32;
    {
        let middle = &mut *p;
        last = &mut *middle;
    }
    *last = 3;
}

fn captured(mut price: i32, day: i32) {
    let old = &mut price;
    println!(
        "{} costs {price}",
        day
    );
}
