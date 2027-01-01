#![allow(unused)]

fn first<'a>(words: &'a Vec<String>) -> &'a String {
    &words[0]
}

fn main() {
    let mut words = Vec::new();
    words.push(String::from("one"));
    let name = &words[0];
    println!("{name}");
    words.push(String::from("two"));
}
