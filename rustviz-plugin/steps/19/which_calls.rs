#![allow(unused)]

fn finish(book: String) {
    drop(book);
}

fn pair() {
    let counts = vec![3, 4];
}

fn empty() {
    let counts: Vec<i32> = vec![ /* later */ ];
    let other = counts;
}

fn give(book: String) {}
fn deliver(book: String) {
    give(book);
}

mod library {
    pub fn drop(ticket: String) {}
}

fn return_ticket(ticket: String) {
    library::drop(ticket);
}
