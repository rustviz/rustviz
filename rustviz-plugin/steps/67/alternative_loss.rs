#![allow(unused)]
fn count(v: &Vec<usize>) -> usize { 1 }

fn append(c: bool, mut v: Vec<usize>) {
    let old = &v;
    if c {
        v.push(
            count(old)
        );
    } else {
        let next = v;
    }
}
