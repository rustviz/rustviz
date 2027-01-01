#![allow(unused)]

struct Book;

impl Book {
    fn trim(&self) -> &'static str {
        "title"
    }
}

fn read(book: Book) {
    let title = book.trim();
    let gone = book;
    println!("{title}");
}
