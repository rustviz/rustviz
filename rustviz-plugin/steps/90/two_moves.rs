#![allow(unused)]
fn keep(book: String) {}
fn post(book: String) {}

fn two_moves(today: bool, book: String) {
    let days: i32;
    days = if today { keep(book); 0 } else { post(book); 1 };
    let later = days;
}

fn two_obstacles(today: bool, mut book: String) {
    let first = &book;
    let days: i32;
    days = if today { post(book); 0 } else { book = String::new(); 1 };
    let later = days;
}
