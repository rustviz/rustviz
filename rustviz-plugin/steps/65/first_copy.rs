#![allow(unused)]

fn show(mut items: Vec<i32>) {
    let first = &items[0];
    let n = *first;
    items.push(5);
    println!("{n}");
}
