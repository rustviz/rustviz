#![allow(unused)]

fn inspect(r: &String) {}
fn pass(r: &String, s: String) -> String { s }
fn take(s: String) {}

fn tail(mut x: String) {
    let delivered = {
        inspect(&x)
    };
    let other = x;
}

fn forwarded(x: String, y: String) {
    let r = &x;
    take(pass(r, y));
}

fn earlier(mut x: String, other: String) {
    x = pass(
        &x,
        other
    );
}

fn last(mut x: String) {
    let r = &x;
    inspect(r)
}

fn between(x: String, y: String) {
    take(pass(&x, y));
}

fn grouped(mut book: String, title: String) {
    let first = (
        ((pass))(
            &book,
            title, // A ) here is only a comment.
        )
    );
    let pages = (
        (book).len()
    );
    let delivered = {
        (inspect(&book)
        )
    };
    let done = book;
}
