#![allow(unused)]

fn length(label: &str) -> usize {
    label.len()
}

fn shorten<'a>(title: &'a str, other: &String) -> &'a str {
    title
}

fn measure(red: String, blue: String) -> usize {
    let books = vec![&red, &blue];
    length(books[0])
}

fn convert_in_a_let(red: String, blue: String) {
    let books = vec![&red, &blue];
    let title: &str = books[0];
    let old = books;
    println!("{title}");
}

fn convert_in_an_assignment(red: String, blue: String) {
    let books = vec![&red, &blue];
    let title: &str;
    title = books[1];
    let old = books;
    println!("{title}");
}

fn convert_a_choice(ready: bool, red: String, blue: String) {
    let books = vec![&red, &blue];
    let title: &str = if ready { books[0] } else { books[1] };
    let old = books;
    println!("{title}");
}

fn measure_a_choice(ready: bool, red: String, blue: String) -> usize {
    let books = vec![&red, &blue];
    length(if ready { books[0] } else { books[1] })
}

fn trim_title(red: String, blue: String) {
    let books = vec![&red, &blue];
    let label = books[0].trim();
    let old = books;
    println!("{label}");
}

fn borrow_slice(red: String, blue: String) {
    let books = vec![&red, &blue];
    let label = books[0].as_str();
    let old = books;
    println!("{label}");
}

fn read_label(books: Vec<&String>) -> &str {
    books[0]
}

fn new_shelf(red: String, blue: String) {
    let books = vec![&red, &blue];
    let selected: Vec<&str> = vec![books[0], books[1]];
    let old = books;
    println!("{selected:?}");
}

fn retain_title(red: String, blue: String, green: String) {
    let books = vec![&red, &blue];
    let label = shorten(books[0], &green);
    let old = books;
    let free = green;
    println!("{label}");
}
