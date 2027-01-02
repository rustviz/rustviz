#![allow(unused)]

// The index is in bounds.
fn lend(index: usize, values: &mut Vec<i32>) -> &i32 {
    return &values[index];
}

fn copy(index: usize, values: &mut Vec<i32>) -> i32 {
    let number = values[index];
    values.push(1);
    number
}
