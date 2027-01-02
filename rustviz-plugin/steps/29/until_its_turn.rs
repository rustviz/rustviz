#![allow(unused)]
fn size(v: &Vec<usize>) -> usize { 0 }

fn add_size(c: bool, mut v: Vec<usize>) {
    let r = &v;
    if c {
        v.push(size(r));
    }
}

fn first(mut v: Vec<usize>) {
    let r = &v;
    v.push(size(r));
}
