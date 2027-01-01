#![allow(unused)]

fn print_first(mut v: Vec<i32>) {
    let first = &v[0];
    println!("{first}");
    v.push(2);
}
