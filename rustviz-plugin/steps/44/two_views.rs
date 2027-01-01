#![allow(unused)]

fn views(a: &String, b: &String) {
    let first = a.as_str();
    let second = b.as_str();
    let copy = first;
    let word = "hello";
    println!("{copy} {second} {word}");
}

fn incoming(a: &String, b: &String) {
    let copy = a;
    let view = copy.as_str();
    println!("{view}");
}
