#![allow(unused)]

fn add(p: &mut i32, n: i32) {
    *p += n;
}

fn name(r: &mut i32) {
    add(r, {
        1
    });
}

fn block(r: &mut i32) {
    add({ r }, {
        1
    });
}

fn copy(r: &mut i32) {
    add(r, {
        let n = *r;
        n
    });
}

fn local(mut x: i32) {
    add({
        let r = &mut x;
        r
    }, {
        1
    });
    let n = x;
}

fn address(mut x: i32) {
    add({ &mut x }, {
        1
    });
    let n = x;
}
