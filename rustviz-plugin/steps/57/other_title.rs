#![allow(unused)]

struct Book {
    name: String,
}

impl Book {
    fn other_title<'a>(&'a self, other: &'a Book) -> &'a str {
        &other.name
    }
}

fn display(mut first: Book, mut second: Book) {
    let name = first.other_title(&second);
    println!("{name}");
    let old = first;
    let next = second;
}
