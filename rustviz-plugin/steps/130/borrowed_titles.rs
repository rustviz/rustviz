#![allow(unused)]
struct Pair {
    left: String,
    right: String,
}
fn read(s: &String) {}
fn tie<'a>(a: &'a mut String, b: &'a mut String) -> &'a mut String {
    a
}

fn later(mut p: Pair) {
    let r = tie(&mut p.left, &mut p.right);
    r.push('.');
    read(&p.left);
}

fn either(mut p: Pair, c: bool) {
    let r = tie(&mut p.left, &mut p.right);
    r.clear();
    if c {
        read(&p.left);
    } else {
        read(&p.right);
    }
}

fn both(mut p: Pair, q: Pair) {
    let r = tie(&mut p.left, &mut p.right);
    r.push('.');
    p = q;
}

fn two_owners(mut p: Pair, mut a: String) {
    let r = tie(&mut p.left, &mut a);
    let q = &mut *r;
    q.push('!');
    read(&p.right);
}

fn text<'a>(a: &'a String, b: &'a String) -> &'a String {
    a
}

fn two_orders(mut p: Pair, c: bool) {
    let r = if c {
        text(&p.left, &p.right)
    } else {
        text(&p.right, &p.left)
    };
    read(r);
    p.left.push('!');
}
