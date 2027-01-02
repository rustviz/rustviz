#![allow(unused)]

fn replaced(mut a: Vec<i32>, mut b: Vec<i32>) {
    let mut p = &mut a;
    let n = p[{
        p = &mut b;
        0
    }];
}

fn shadow(mut a: Vec<i32>, mut b: Vec<i32>, mut c: Vec<i32>) {
    let p = &mut a;
    let n = p[{
        let mut p = &mut b;
        p = &mut c;
        0
    }];
}
