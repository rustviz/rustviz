#![allow(unused)]

fn split(line: String, middle: usize) {
    let left = &line[..middle];
    let right = &line[middle..];
    println!("{left}");
    println!("{right}");
    let owned = line;
}
