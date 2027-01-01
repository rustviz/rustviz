#![allow(unused)]

// The two positions are character boundaries, in order.
fn read(text: &String, start: usize, end: usize) {
    let word = &text[start..end];
    println!("{word}");
}

fn prefix(text: &str, end: usize) -> &str {
    &text[..end]
}

fn show(word: &str) {
    println!("{word}");
}

fn pass(mut text: String, start: usize) {
    show(&text[start..]);
    text.push('.');
}
