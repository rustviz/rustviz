#![allow(unused)]
fn take(book: String) {}

fn choose(c: bool, a: String, b: String) {
    let book =
        if c {
            let first = a;
            first
        } else {
            b
        }
    ;
    take(book);
}

fn another(c: bool, a: String, b: String) {
    let book;
    book = (
        if c {
            a
        } else {
            b
        }
    );
    take(book);
}
