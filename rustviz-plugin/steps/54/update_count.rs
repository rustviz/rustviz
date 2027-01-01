#![allow(unused)]

fn slot(n: &mut i32) -> &mut i32 {
    n
}

fn main() {
    let mut count = 1;
    let c = slot(&mut count);
    *c += 1;
    println!("{count}");
}

fn through(mut total: i32) {
    let ptr = slot(&mut total);
    let q = &mut *ptr;
    *q = 3;
    let seen = total;
}

fn shared(mut size: i32) {
    let link = slot(&mut size);
    let view = &*link;
    let old = *view;
    let copy = size;
}
