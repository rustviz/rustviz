#![allow(unused)]

fn edit(x: &mut Option<String>) { *x = None; }

// Reading q at the end forces all the assignments to p to
// fit, even on the way where q never receives another address.
fn twice(c: bool, mut a: Option<String>, mut b: Option<String>) {
    let mut p = &mut a;
    let q = &mut *p;
    if c {
        p = &mut *q;
    } else {
        p = &mut b;
        p = &mut b;
        edit(&mut a);
        edit(&mut b);
    }
}

fn third(c: bool, mut a: Option<String>, mut b: Option<String>) {
    let mut p = &mut a;
    let q = &mut *p;
    if c {
        p = &mut *q;
    } else {
        p = &mut b;
        p = &mut b;
        p = &mut b;
        edit(&mut a);
        edit(&mut b);
    }
}

fn read(x: &Option<String>) {}

// At the first break after q gets its new address, using p
// again needs its old loan. The use of q in the other branch
// can add a conflict at that very insertion.
fn across(c: bool, mut a: Option<String>) {
    let mut p = &mut a;
    let mut q = &mut *p;
    a = None;
    q = &mut a;
    if c {
        read(q);
    } else {
        read(q);
        p = &mut *q;
    }
}

// Both inputs borrow the same place immutably. The compiler
// can cite the first even when p holds the second.
fn shared(mut a: Option<String>) {
    let mut p = &a;
    let q = p;
    p = &a;
    read(q);
    read(p);
    a = None;
}

fn copies(c: bool, mut a: Option<String>, d: Option<String>) {
    let mut p = &a;
    let mut q = p;
    let mut r = &a;
    p = q;
    p = &d;
    if c {
        p = &a;
        r = &d;
    } else {
        read(q);
        q = r;
    }
    edit(&mut a);
}
