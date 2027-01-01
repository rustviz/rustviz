#![allow(unused, path_statements)]

struct P {
    left: String,
    right: String,
    count: usize,
}

fn text(t: String) {}
fn size(x: &String) -> usize { x.len() }
fn add(a: &usize, b: usize) -> usize { *a + b }

fn together(p: P) -> (String, String) {
    (p.right, p.left)
}

fn calculation(p: P) -> usize {
    let n = p.count + p.count;
    n + size(&p.left)
}

fn choose(mut p: P) -> String {
    let s = p.left;
    p = P { right: s, count: p.count, left: p.right };
    p.right
}

fn contribute(p: P) -> P {
    P { right: p.left, count: p.count + 1, left: p.right }
}

fn unused(p: P) {
    p.count;
    p.left;
}

fn waiting(mut p: P) -> usize {
    add(&p.count, {
        let v = p.left;
        p.count
    })
}

fn block(mut p: P) -> String {
    let t = {
        let r = &p.count;
        let n = *r;
        p.right
    };
    t
}

fn all(p: P) {
    text(p.left);
    text(p.right);
    let k = p.count;
}

fn copy_to(mut p: P, x: &mut usize) {
    let mut n = p.count;
    *x = p.count;
    n += p.count;
}

fn after_call(mut p: P) -> usize {
    change(&mut p);
    let t = p.left;
    p.count
}
fn change(p: &mut P) {}

fn opaque(p: P) {
    let a = &p.left;
    let b = &p.right;
    let x = size(a);
    let y = size(b);
    let z = p.left;
}

fn reassign(mut p: P) {
    let a = &p.left;
    let b = p.right;
    let c = p.left;
    p = P { left: c, right: b, count: 1 };
}

fn mixed(mut p: P) {
    let r = &p;
    let s = &p.right;
    let x = r;
    let y = s;
    let t = p.left;
}

fn split(mut p: P) -> String {
    let count = p
        .count;
    (p)
        .right
}

fn grouped(p: P) {
    let r = &((p).left);
    let x = (p /* note */).count;
    let t = ((p).right);
    let q = r;
}

impl P {
    fn set_count(&mut self, n: usize) {}
}

fn call(mut p: P) {
    let r = &p.left;
    p.set_count(size(r));
}

fn arguments(mut p: P) {
    let r = &p.left;
    let s = &p.right;
    p.set_count(size(r) + size(s));
}
