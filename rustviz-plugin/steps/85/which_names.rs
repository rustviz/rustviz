#![allow(unused)]

fn longest<'a>(x: &'a String, y: &'a String) -> &'a String {
    if x.len() > y.len() { x } else { y }
}

fn first(text: &String) -> &String { text }

fn show(c: bool, mut name: String, nick: String, title: String) {
    let shown;
    if c {
        shown = longest(&name, &nick);
    } else {
        shown = &title;
    }
    let w = first(shown);
    println!("{w}");
    name.push('!');
}
