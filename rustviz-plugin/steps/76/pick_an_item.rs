#![allow(unused)]

// Assume i is in bounds.
fn show(mut items: Vec<i32>, i: usize) {
    let chosen = &items[i];
    println!("{chosen}");
    items.push(3);
}

fn first(mut items: Vec<i32>) {
    let first = &items[0];
    println!("{first}");
    items.push(1);
}
