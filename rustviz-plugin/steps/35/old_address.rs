#![allow(unused)]

fn after(c: bool, mut n: u8) {
    let old = &n;
    n = (
        match (c) {
            false => (n
            ),
            true => 1,
        }
    );
    let page = n;
}

fn earlier(c: bool, mut book: String, next: String) {
    let old = &book;
    book = (
        if c {
            (book
            )
        } else {
            next
        }
    );
    let last = book;
}
