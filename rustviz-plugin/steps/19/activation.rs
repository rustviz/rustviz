#![allow(unused)]

fn one(mut v: Vec<usize>) {
    let r = &v;
    v.push(r.len());
}

fn two(mut v: Vec<usize>) {
    let r = &v;
    let q = &v;
    v.push(r.len() + q.len());
}

fn copied(mut v: Vec<usize>) {
    let q;
    let r = &v;
    q = &*r;
    v.push(r.len() + q.len());
}

fn through(p: &mut Vec<usize>) {
    let view = &*p;
    p.push(view.len());
}

fn done(mut v: Vec<usize>) {
    let r = &v;
    let n = r.len();
    v.push(n);
}

fn later(mut v: Vec<usize>) {
    v.push({
        let r = &v;
        r.len()
    });
}
