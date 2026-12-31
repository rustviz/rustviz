#![allow(unused)]

fn keep(n: i32) -> i32 {
    n
}

fn first(mut x: i32) -> i32 {
    let q = &mut x;
    let n = *q;
    x = 0;
    n
}

fn give(mut x: i32) -> i32 {
    let q = &mut x;
    keep(*q)
}

fn double(r: &i32) -> (i32, i32) {
    let pair = (*r, *r);
    pair
}

fn copy_to(dst: &mut (i32, i32), src: &(i32, i32)) {
    *dst = *src;
}

fn through_a_block(r: &mut i32) -> i32 {
    let q = &mut *r;
    *q + {
        *r = 5;
        *r
    }
}

fn out(mut x: i32) -> i32 {
    let n = {
        let r = &mut x;
        *r
    };
    x += 1;
    n
}
