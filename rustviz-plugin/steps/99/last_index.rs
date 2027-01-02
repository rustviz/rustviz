#![allow(unused)]

fn literal(v: Vec<i32>) {
    let n = v[{ 0 }];
}

fn variable(v: Vec<i32>, i: usize) {
    let n = v[{
        let j = i;
        i
    }];
}
