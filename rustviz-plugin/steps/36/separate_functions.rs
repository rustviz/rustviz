#![allow(unused)]
fn add(p: &mut i32) { *p += 1; }

fn call(c: bool, p: &mut i32) {
    if c { add(p); }
}

fn star(c: bool, p: &mut i32) {
    if c { *p += 1; }
}

fn local(c: bool, mut n: i32) {
    if c {
        let p = &mut n;
        add(p);
    }
}

fn address(c: bool, p: &mut i32) {
    if c { add(&mut *p); }
}

fn only_a_name(p: &mut i32) {
    match p { _ => *p = 1 }
}

fn block(c: bool, p: &mut i32) {
    if c { add({ p }); }
}

fn pointer(p: &mut i32) {
    add(&mut *p);
}
