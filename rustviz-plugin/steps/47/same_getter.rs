#![allow(unused)]

struct Book { name: String }

impl Book {
    fn name(&self) -> &String { &self.name }
}

fn read(book: Book) {
    let name = book.name();
    let copy = name;
    let next = book;
}

fn wait(book: Book, name: u8) {
    book.name();
}
