#![allow(unused)]
fn give(book: String) {}

fn return_a_book(today: bool, book: String) {
    let days: i32;
    days = if today {
        give(book);
        0
    } else {
        1
    };
    let later = days;
}
