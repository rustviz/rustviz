#![allow(unused)]

fn first(text: &str) -> &str { text }

fn draw(printed: bool, mut title: String) {
    let text: &str = if printed { &title } else { "" };
    let shown = first(text);
    println!("{shown}");
    title.push('!');
}

fn line<'a>(heading: &'a str, body: &'a str) -> &'a str {
    if heading.len() > 0 { heading } else { body }
}

fn title(printed: bool, heading: String, mut body: String) {
    let start: &str = if printed { &heading } else { "" };
    let shown = line(start, &body);
    println!("{shown}");
    body.push('!');
}
