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
