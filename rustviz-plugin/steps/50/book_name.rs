#![allow(unused)]

struct Book {
    name: String,
    author: String,
}

impl Book {
    fn name(&self) -> &str { &self.name }
    fn author(&self) -> &String { &self.author }
}

fn read(mut book: Book) {
    let name = book.name();
    let copy = name;
    book = Book { name: String::new(), author: String::new() };
}
