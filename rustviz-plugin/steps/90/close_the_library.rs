#![allow(unused)]
fn put_away(book: String) {}

fn close_the_library(early: bool, book: String) {
    if early { (); let title = book; put_away(title); } else { (); (); }
    let closed = true;
}

fn ready() -> bool { true }
