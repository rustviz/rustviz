#![allow(unused)]
fn read(page: &String) {}

fn borrow_a_book(first: bool, novel: String, guide: String) {
    let book: &String;
    book = match first {
        true => &novel,
        _ => &guide,
    };
    read(book);
}
