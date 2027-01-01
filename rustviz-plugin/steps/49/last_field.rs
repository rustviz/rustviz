#![allow(unused)]

struct Number(u8);
struct Book { n: u8 }

impl Number {
    fn value(&self) -> &u8 {
        return &self.0
    }
}

impl Book {
    fn value(&self) -> &u8 {
        return
            &self.n
    }
}

fn read(book: Book, number: Number) {
    let n = book.value();
    let x = number.value();
    let a = book;
    let b = number;
}
