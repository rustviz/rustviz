#![allow(unused)]

// Both positions exist. Follow each pair of brackets to its print.
fn pair(mut items: Vec<i32>) {
    let left = &items[0]; let right = &items[1];
    println!("{left}");
    println!("{right}");
    items.push(2);
}
