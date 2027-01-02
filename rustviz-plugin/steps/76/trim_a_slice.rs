#![allow(unused)]

// The first two characters are ASCII. The start is a valid byte boundary.
fn short(mut text: String) {
    let word = text[..2].trim();
    println!("{word}");
    text.push('.');
}

fn suffix(text: &mut String, start: usize) {
    let word = text[start..].trim();
    println!("{word}");
    text.push('.');
}

fn through_parent(mut text: String) {
    let next = &mut text;
    let word = next[..2].trim();
    println!("{word}");
    text.push('.');
}
