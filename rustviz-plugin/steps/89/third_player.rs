#![allow(unused)]

fn lead<'a>(a: &'a mut i32, b: &'a mut i32) -> &'a mut i32 {
    if *a > *b { a } else { b }
}

fn bonus(tie: bool, mut a: i32, mut b: i32, mut c: i32) {
    let p = if tie {
        &mut c
    } else {
        lead(&mut a, &mut b)
    };
    *p += 1;
    a = 0;
    b = 0;
    c = 0;
}

fn watch(tie: bool, mut a: i32, mut b: i32, mut c: i32) {
    let r;
    {
        let p = if tie { &mut c } else { lead(&mut a, &mut b) };
        r = &*p;
    }
    let score = *r;
}
