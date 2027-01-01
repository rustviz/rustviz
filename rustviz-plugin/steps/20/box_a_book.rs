#![allow(unused)]

fn box_a_book(mut book: String) {
    let r = &mut book;
    let gift = Box::new(r);
    println!("{gift}");
    let sold = book;
}

fn store_book(book: &mut String) {
    let gift = Box::new(book);
}

fn has_no_title(title: &str) -> bool {
    title.is_empty()
}

fn plain_title(title: &str) -> bool {
    title.is_ascii()
}

fn written_title(title: &str) -> String {
    title.to_string()
}
