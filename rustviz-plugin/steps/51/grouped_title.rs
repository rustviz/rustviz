#![allow(unused)]

struct Book { name: String }

impl Book {
    fn title(&self) -> &str {
        (return (
            &self.name
        )
        )
    }
}

fn read(book: Book) {
    let title = (
        book.title()
    );
    let next = book;
}
