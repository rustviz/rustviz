#![allow(unused)]

fn first(mut c: Vec<i32>, b: bool) {
    let p = &c[0];
    c.push(if b {
        1
    } else {
        *p
    });
}

fn copied(mut c: Vec<i32>, b: bool) {
    let p = &c[0];
    let q = p;
    c.push(if b { *p } else { *q });
}

fn matched(mut c: Vec<i32>, i: i32) {
    let p = &c;
    c.push(match i {
        0 => { let q = p; 1 }
        _ => 2,
    });
}

fn further(mut c: Vec<i32>, b: bool, k: bool) {
    let p = &c[0];
    c.push(if b {
        if k { 1 } else { *p }
    } else {
        2
    });
}

fn two(mut c: Vec<i32>, b: bool) {
    let p = &c[0];
    let q = &c[1];
    c.push(match b { false => *p, true => *q });
}

fn earlier(mut c: Vec<i32>, b: bool) {
    let p = &c[0];
    let n = *p;
    c.push(if b { n } else { *p });
}

fn mention(mut c: Vec<i32>, b: bool) {
    let p = &c[0];
    c.push(if b {
        match p { _ => () }
        1
    } else {
        2
    });
}
