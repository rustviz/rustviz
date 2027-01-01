#![allow(unused)]

fn separate(v: Vec<i32>, c: bool) {
    let i = if c { 0 } else { 1 };
    let x = &v[i];
    println!("{x}");
}

fn inline(v: Vec<i32>, c: bool) {
    let x = &v[if c { 0 } else { 1 }];
    println!("{x}");
}
