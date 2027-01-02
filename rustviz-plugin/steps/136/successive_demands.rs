#![allow(unused)]
fn read(x: &Option<String>) {}
fn fill(x: &mut Option<String>) { *x = None; }

fn before_fill(mut a: Option<String>, c: bool) {
    let mut p = &mut a;
    let q;
    if c {
        p = &mut a;
    }
    q = &mut *p;
}

fn after_reset(mut a: Option<String>, mut b: Option<String>) {
    let mut p = &mut a;
    let mut q = &mut *p;
    if let Some(s) = p {
        s.clear();
        p = &mut b;
        fill(p);
    } else {
        p = &mut b;
    }
    q = &mut *p;
    read(&a);
    read(p);
}

fn crossing(mut a: Option<String>, mut b: Option<String>) {
    let mut p = &mut a;
    let mut q = &mut *p;
    p = &mut b;
    read(&a);
    q = &mut a;
    if let Some(ref s) = a {
        fill(&mut a);
        read(p);
    }
}

fn scopes(mut a: Option<String>, b: Option<String>, c: bool) {
    let mut p = &a;
    if let Some(s) = p {
        if c {
            p = &b;
            a = None;
        }
        read(p);
    }
    read(p);
}

fn earlier(a: Option<String>, mut b: Option<String>, c: bool) {
    let mut p = &a;
    let mut q = &b;
    if c {
        p = q;
    } else {
        q = &a;
        b = None;
    }
    read(q);
}
