#![allow(unused)]

// The first character is ASCII.
fn maybe(mut text: String, count: bool) {
    if count {
        let n = text[0..1].len();
        println!("{n}");
    }
    text.push('.');
}

fn two_ends(mut text: String, front: bool) {
    let part = if front { text[..1].trim() } else { text[1..].trim() };
    println!("{part}");
    text.push('.');
}
