#![allow(unused)]

fn pair(a: &i32, b: &i32, c: ()) {}
fn one(a: &i32, b: ()) {}

fn repeated(mut x: i32) {
    let r = &x;
    pair(r, r, {
        let k = 1;
    });
    x = 2;
}

fn nested(mut x: i32, mut y: i32) {
    let r = &x;
    let s = &y;
    pair(r, &x, {
        one(s, {
            let k = 3;
        });
        let next = 4;
    });
    let again = r;
    x = 5;
    y = 6;
}

fn two(mut x: i32) {
    pair(&x, &x, ());
    x += 1;
}

fn text(s: &str) {}
fn literal(s: &str) {
    text(s);
    text("also");
}

fn renew(mut x: i32) {
    let r = &x;
    r; let q = &x;
    q;
}

fn h(a: &i32, b: ()) {}
fn share(mut x: i32) {
    h(&x, { h(&x, ());
    });
    h(&x, {});
    let r = &x;
    let s = &x;
    r;
    h(&x, {});
    h(s, ());
    x = 1;
}
