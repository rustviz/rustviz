#![allow(unused)]
fn total(x: &Vec<usize>, y: &Vec<usize>) -> usize { 0 }

fn same(mut v: Vec<usize>) {
    let r = &v;
    let q = r;
    v.push(total(r, q));
}

fn separate(c: bool, mut v: Vec<usize>) {
    let r = &v;
    let q = &v;
    if c { v.push(total(r, q)); }
}
