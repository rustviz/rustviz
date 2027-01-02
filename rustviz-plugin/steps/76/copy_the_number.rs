#![allow(unused)]

// Assume the vector has a first item.
fn copy(mut values: Vec<i32>) {
    let n = values[0];
    values.push(n);
    println!("{n}");
}

fn borrow(values: &mut Vec<i32>) {
    let first = &values[0];
    println!("{first}");
    values.push(3);
}
