#![allow(unused)]
fn read(book: &String) {}
fn take(book: String) {}

fn visit(c: bool, mut book: String) {
    if c {
        read(
            &book
        );
    } else {
        take(
            book
        );
    }
}

fn give(c: bool, mut book: String) {
    if c {
        let first = book;
    }
}
