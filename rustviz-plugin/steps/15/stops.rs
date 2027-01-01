#![allow(unused)]

fn nested(mut book: String, mut done: (), title: String) {
    let old = &book;
    done = (book = (
        title
    ));
}

fn whole(mut book: (String,), mut done: (), title: String) {
    let old = &book;
    let ticket = (done = (book = ((
        title,
    )
    )), 1);
}

fn immediate(mut price: i32) {
    let old = &price; price = 4;
}

fn two(book: String, day: i32) {}

fn passing(book: String) {
    let old = &book;
    two(book, {
        let day = 2;
        day
    });
}

fn prices(day: i32, mut price: i32) {
    {
        let price = 2; let first = day; let again = day;
        let copy = day; } let next = day; price = next;
}

fn empty(day: i32) {
    let price:
    i32; let next = day; price = next;
}

fn twice(day: i32, mut price: i32) {
    { let price = 2; let first = day; let again = day; } let price = 3;
    let cost = price;
}
