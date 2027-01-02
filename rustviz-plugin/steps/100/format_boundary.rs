#![allow(unused)]

struct Envelope<'a> {
    view: View<'a>,
    name: String,
}

struct View<'a> {
    text: &'a mut String,
}

fn read(mut text: String) {
    let pair = (&mut text, 1);
    println!("{}", pair.0);
}

fn show(text: String) {
    let pair = (Some(&text), 1);
    println!("{}", pair.1);
}

fn address(mut text: String, name: String) {
    let letter = Envelope { view: View { text: &mut text }, name };
    println!("{}", letter.name);
}

fn draw(pair: (String, String)) {
    let first = pair.0;
    println!("{} {}", first, pair.1);
}
