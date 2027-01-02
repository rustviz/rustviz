#![allow(unused)]

// The list has at least one item.
fn show(items: &mut Vec<i32>) {
    let first = &items[0];
    println!("{first}");
    items.push(1);
}

fn first(items: &mut Vec<i32>) -> &i32 {
    &items[0]
}

fn twice(items: &mut Vec<i32>) {
    let head = &items[0];
    let number = *head;
    items.push(number);
}
