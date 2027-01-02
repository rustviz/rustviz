#![allow(unused)]
fn all(c: bool, mut a: Vec<usize>, b: Vec<usize>) {
    let p = &a;
    let q = if c { &a } else { &b };
    a.push(p.len() + q.len());
}

fn cooccurring(c: bool, mut a: Vec<usize>, b: Vec<usize>) {
    let p = if c { &a } else { &b };
    let q = p;
    a.push(p.len() + q.len());
}

fn exclusive(c: bool, mut a: Vec<usize>, b: Vec<usize>) {
    let p;
    let q;
    if c {
        p = &a;
        q = &b;
    } else {
        q = &a;
        p = &b;
    }
    a.push(p.len() + q.len());
}

fn crosses(c: bool, d: bool, mut a: Vec<usize>, b: Vec<usize>) {
    let p = if c { &a } else { &b };
    let q = if d { &a } else { &b };
    a.push(p.len() + q.len());
}

fn cardinality(c: bool, mut a: Vec<usize>) {
    let p = &a;
    let q = if c { p } else { &a };
    a.push(p.len() + q.len());
}
