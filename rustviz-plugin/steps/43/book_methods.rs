#![allow(unused)]

struct Book {
    name: String,
}

impl Book {
    fn name(&self) -> &String { &self.name }
    fn edit(&mut self) -> &String { &self.name }
    fn take(self) {}
}

fn read(mut book: Book) {
    let title = book.edit();
}
