#![allow(unused)]

fn read(book: &String) -> &String { book }

fn title(book: String) {
    let page = (
        read((
            &book
        ))
    );
    let next = book;
}

fn saved(book: String) {
    let page = read(&book);
    let copy = (
        page
    );
    let next = book;
}
