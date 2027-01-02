#![allow(unused)]

fn separate(c: bool, a: Vec<i32>, b: Vec<i32>) {
    let v = if c { a } else { b };
    let item = &v[0];
    println!("{item}");
}

fn inline(c: bool, a: Vec<i32>, b: Vec<i32>) {
    let item = &(if c { a } else { b })[0];
    println!("{item}");
}

fn inside(c: bool, a: Vec<i32>) {
    let item = &a[if c { 0 } else { 1 }];
    println!("{item}");
}
