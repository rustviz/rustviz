#![allow(unused, unused_parens)]
struct Book {
    r#type: String,
    r#title: String,
}

fn read_title(r#book: Book) {
    let line = &book.title;
    let /* 📖 */ Book {
        r#type, ..
    } =
        book;
    let copy = line;
}

fn borrow_twice(mut b: Book) {
    let a = &b.title; let q = &b.title;
    let s = &b.r#type;
    let last = q;
    let branch = a;
    let again = a;
    let title = b.title;
    let t = s;
}

fn move_field(mut b: Book) {
    let r = (
        &(b).
            title
    );
    /* Between
       statements */
    let k = (
        r
    );
    let word = (
        b.r#type
    );
}

fn leave(p: Book) {}
fn keep_both(mut p: Book) {}

struct Ticket {
    café: String,
    seat: String,
}
fn show_ticket(p: Ticket) {
    let seat = &p.seat;
    let t = p.café;
    let reservation = seat;
}
