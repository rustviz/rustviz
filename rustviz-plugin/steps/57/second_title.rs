#![allow(unused)]

struct Book {
    name: String,
}

fn title<'a>(first: &Book, second: &'a Book) -> &'a str {
    &second.name
}

fn display(mut first: Book, mut second: Book) {
    let name = title(&first, &second);
    let old = first;
    println!("{name}");
    let next = second;
}
