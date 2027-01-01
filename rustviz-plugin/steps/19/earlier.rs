#![allow(unused)]

fn add(p: &mut i32, n: i32) {
    *p += n;
}

fn direct(p: &mut i32) {
    let r = &*p;
    add(p, *r);
}

fn last_copy(mut v: Vec<usize>) {
    let r = &v;
    let next = r;
    v.push(next.len());
}

fn other(mut v: Vec<usize>, w: Vec<usize>) {
    let a = &v;
    let b = &w;
    v.push(a.len() + b.len());
}

fn three(mut v: Vec<usize>) {
    let a = &v;
    let b = &v;
    let c = &v;
    v.push(a.len() + b.len() + c.len());
}

fn flat(mut v: Vec<usize>) { let r = &v; v.push(r.len()); }

fn in_argument(mut v: Vec<usize>) {
    let r = &v;
    v.push({
        let q = &*r;
        q.len()
    });
}
