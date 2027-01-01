#![allow(unused)]

fn show(r: &mut String, day: i32) {
    let old = &mut *r;
    println!(
        "{} {}",
        r,
        day
    );
}

fn append(mut pages: Vec<usize>) {
    let view = &pages;
    let done = (pages.push(
        view.len()
    )
    );
}

fn change(mut book: String) {
    let old = &book;
    let done = (book.push(
        '!'
    )
    );
}
