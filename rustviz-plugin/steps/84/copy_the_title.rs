#![allow(unused)]
fn copied_text() {
    let mut books = vec!["Heidi", "Emma"];
    let first = books[0];
    books.push("Robinson Crusoe");
    let list = books;
    println!("{first}");
}

fn first_book(mut red: String, mut blue: String) {
    let mut books = vec![&red, &blue];
    let title = books[0];
    books.clear();
    let list = books;
    println!("{title}");
    red.push('!');
    blue.push('!');
}

fn next_title(ready: bool, red: String, blue: String) {
    let books = vec![&red, &blue];
    let title = books[0];
    if ready && !title.is_empty() {
        println!("{title}");
    }
    let list = books;
    let pair = (red, blue);
}

fn same_title(mut red: String, mut blue: String) {
    let books = vec![&red, &blue];
    let first = books[0];
    let second = books[1];
    let saved = first;
    println!("{} {} {}", first, second, saved);
}
