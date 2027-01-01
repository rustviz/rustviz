#![allow(unused)]

struct Book { name: String }

impl Book {
    fn title<'a>(&'a self, other: &'a str) -> &'a str {
        return &self.name;
    }
}

fn read(book: Book, mut other: String) {
    let text = book.title(&other);
    other = String::new();
    let next = book;
}
