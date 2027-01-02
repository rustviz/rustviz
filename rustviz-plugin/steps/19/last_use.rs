#![allow(unused)]

fn across(mut x: i32) {
    let q: &mut i32;
    {
        let r = &mut x;
        q = &mut *r;
    }
    *q = 2;
}

fn another(mut x: i32) {
    let p = &mut x;
    let q: &mut i32;
    {
        let r = &mut *p;
        q = &mut *r;
    }
    let last = &mut *q;
    *last = 3;
    *p = 4;
}

fn two(mut x: i32) {
    let a: &i32;
    let b: &i32;
    {
        let p = &mut x;
        a = &*p;
        b = &*p;
    }
    let n = *b;
    let copy = a;
    println!("{copy}");
}

fn receive(a: &mut i32, value: i32) {
    *a = value;
}

fn waiting(mut x: i32) {
    receive({
        let r = &mut x;
        &mut *r
    }, {
        let n = 1;
        n + 1
    });
}
