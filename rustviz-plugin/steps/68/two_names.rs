#![allow(unused)]

fn second<'a>(mut left: &'a String, right: &'a String) -> &'a String {
    left = right;
    left
}

fn keep_first<'a>(mut left: &'a String, right: &'a String) -> &'a String {
    let before = left;
    left = right;
    println!("{left}");
    before
}
