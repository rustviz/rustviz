#![allow(unused)]

type Book = ((String, String), String);

fn whole(mut book: Book, next: (String, String)) {
    let names = book.0;
    book.0 = next;
    println!("{}", book.0 .1);
}

fn separate(mut book: Book, first: String, last: String) {
    let a = book.0 .0;
    let b = book.0 .1;
    book.0 .1 = last;
    book.0 .0 = first;
    let full = book;
}

fn survivors(mut book: Book, next: (String, String)) {
    let first = book.0 .0;
    book.0 = next;
    let last = book.0 .1;
}

fn switch(mut book: Book) {
    let temp = book.0 .0;
    book.0 .0 = book.0 .1;
    book.0 .1 = temp;
}

fn mixed(mut book: Book) {
    let first = &mut book.0 .0;
    book.0 .1.push('!');
    first.push('?');
    println!("{}", book.1);
}
