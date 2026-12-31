#![allow(unused)]

fn before(mut x: i32) {
    let r = &mut x;
    let q = &mut *r;
    let y = x + 1;
    let z = y;
}

fn after(mut s: String) {
    let pen = &mut s;
    pen.push_str("!");
    let view = &s;
    let copy = view;
}

fn waiting(mut s: String) {
    let pen = &mut s;
    s.push_str({
        let suffix = ".";
        suffix
    });
    let size = s.len();
}

fn place(mut pen: &mut String) {
    let q = &mut *pen;
    q.push_str(".");
    let r = pen;
    r.push_str("!");
}

fn change(mut x: i32) {
    let r = &mut x;
    x += 1;
    let y = x;
}
