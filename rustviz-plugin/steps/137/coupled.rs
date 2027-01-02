#![allow(unused)]

fn read(x: &Option<String>) {}
fn fill(x: &mut Option<String>) {}
fn show(s: &String) {}

fn through_both(e: bool, g: bool, mut a: Option<String>, mut b: Option<String>) {
    let mut p = &mut a;
    let mut q = &mut *p;
    if e {
        fill(&mut b);
        if let true = g {
            p = &mut *q;
            fill(&mut a);
        }
    } else {
        if let Some(ref mut s) = b {
            s.clear();
            p = q;
            read(p);
        }
    }
}

fn crossing(n: u8, mut a: Option<String>, mut b: Option<String>, mut d: Option<String>) {
    let mut p = &mut a;
    let mut q = &mut *p;
    if let Some(s) = &d {
        fill(q);
        match n {
            0 => {
                q = &mut b;
                fill(&mut d);
                fill(&mut b);
            }
            _ => {
                p = &mut *q;
            }
        }
    }
    fill(&mut a);
}

fn before_and_after(mut a: Option<String>) {
    let mut q = &mut a;
    fill(q);
    if let Some(ref s) = a {
        show(s);
    } else {
        q = &mut a;
    }
    let r = &mut a;
}

fn empty(e: bool, mut a: Option<String>, mut b: Option<String>) {
    let mut p = &mut a;
    let mut q = &mut *p;
    let r;
    let t;
    if e {
        r = &mut b;
        a = None;
    } else {
        if let Some(s) = &mut b {
            show(s);
            q = p;
            t = p;
        }
    }
    read(&b);
}

fn shared(c: bool, g: bool, mut a: Option<String>, mut b: Option<String>) {
    let p = &a;
    let q;
    if let Some(s) = &a {
        show(s);
        if let Some(t) = &mut b {
            show(t);
            read(p);
        }
        q = &a;
    } else {
        read(p);
        if c {
            if g {
                q = p;
                read(p);
            } else {
                b = None;
                a = None;
            }
        }
    }
}

fn main() {}
