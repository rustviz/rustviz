#![allow(unused, unused_parens)]

fn label<'a, 'b: 'a>(left: &'b str, right: &'a str, ready: ()) -> &'a str {
    left
}

fn main() {
    let card = String::from("Ada");
    let name = card.as_str();
    let text = label(name, (name), {
        let copies = 2;
    });
    println!("{text}");
    let keep = card;
}
