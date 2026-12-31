#![allow(unused)]
struct Book {
    title: String,
    author: String,
}

fn read_title(mut b: Book) {
    let r = &b.title;
    let last = r;
}

fn read_again(mut b: Book) {
    let r = &b.author;
    let s = &b.author;
    let t = r;
    let u = s;
    let name = b.author;
}

fn no_borrow(mut b: Book) {
}

fn open_book(b: Book) {
    let Book { author, .. } = b;
}
