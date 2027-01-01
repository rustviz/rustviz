#![allow(unused)]
fn add(p: &mut i32) {
    *p += 1;
}

fn directly(c: bool, r: &mut i32) {
    if c {
        add(r);
    }
    add(r);
}

fn block(r: &mut i32) {
    add({ r });
}

fn kept(mut n: i32) -> i32 {
    let r = &mut n;
    let value = {
        let p = &mut *r;
        *p
    };
    n = 0;
    value
}

fn empty(mut u: ()) {
    let value = {
        let p = &mut u;
        *p
    };
    u = ();
}

fn after_the_brace(mut n: i32) {
    let last: &mut i32;
    {
        let p = &mut n;
        last = &mut *p;
    }
    add(last);
    let result = n;
}
