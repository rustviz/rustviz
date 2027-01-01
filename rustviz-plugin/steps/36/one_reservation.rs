#![allow(unused)]
fn count(a: &Vec<usize>, b: &Vec<usize>) -> usize { 1 }

fn choose(c: bool, mut v: Vec<usize>) {
    let first = &v;
    let copy = first;
    if c {
        v.push(
            count(first, copy)
        );
    }
    let saved = v;
}

fn through(v: &mut Vec<usize>) {
    let first = &*v;
    let copy = &*first;
    v.push(
        count(first, copy)
    );
}
