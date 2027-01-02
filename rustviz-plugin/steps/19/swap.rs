#![allow(unused)]

fn swap(a: &mut i32, b: &mut i32) {
    let t = *a;
    *a = *b;
    *b = t;
}

fn local(mut x: i32, mut y: i32) {
    let a = &mut x;
    let b = &mut y;
    let t = *a;
    *a = *b;
    *b = t;
}

fn change(a: &mut i32, b: &i32) {
    let old = &*a;
    *a = *b;
    let now = *a;
}

fn same(a: &mut i32) {
    *a = *a;
}

fn last(a: &mut i32) {
    let b = &*a;
    *a = *b;
}

fn shadow(mut x: i32, a: &mut i32) {
    let b = &mut x;
    let x = *b;
    *a = *b;
    *b = x;
}
