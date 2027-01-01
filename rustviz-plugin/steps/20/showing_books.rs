#![allow(unused)]

fn show(books: &Vec<String>) {
    println!("{books:?}");
}

fn number(books: &Vec<&String>) -> usize {
    books.len()
}

fn sort(books: &mut Vec<String>) {
    books.sort();
}

fn print(s: &String) {
    println!("{s}");
}

fn fix(s: &mut String) {
    s.push('!');
}

fn show_books(a: String, b: String) {
    show(&vec![a, b]);
}

fn extra_books(a: String, b: String) {
    let count = number(&vec![&a, &b]);
    let shelf = vec![a, b];
}

fn holiday(a: String, b: String) {
    sort(&mut vec![a, b]);
}

fn show_title(s: String) {
    print(&s.clone());
    print(&format!("{s}!"));
    print(&String::from("book"));
}

fn update_title(s: String) {
    fix(&mut s.clone());
}

fn add_books(mut books: Vec<String>, a: String, b: String) {
    books.append(&mut vec![a, b]);
}

fn select(a: String, b: String) {
    let books = vec![a];
    let found = books.contains(&b.clone());
}

fn write_book(a: String) {
    show(&vec![a; 3]);
}

fn early(a: String) {
    show(&vec![a.clone()]);
    let pair = vec![a];
}

fn count(books: &Vec<i32>) -> usize {
    books.len()
}

fn places() {
    let answer = count(&vec![1, 2, 3]);
}

fn first_book(a: String, b: String) {
    println!("{}", number(&vec![&a, &b]));
    let both = vec![a, b];
}

fn arrange(books: &Vec<String>, n: usize) {}

fn arrange_books(a: String) {
    arrange(&vec![a], {
        let left = vec![1, 2];
        left.len()
    });
}

fn borrow_many(a: String, b: String) {
    let sizes = vec![number(&vec![&a]), number(&vec![&b])];
    let both = vec![a, b];
}

fn same_books(a: String, b: String) {
    let found = &vec![a] == &vec![b];
}

fn gather(a: String, b: String) {
    let mut books = vec![&a];
    books.append(&mut vec![&b]);
    let size = books.len();
    let titles = vec![a, b];
}

fn count_titles(a: String, b: String) {
    let n = number(&mut vec![&a, &b]);
    let pair = vec![a, b];
}

fn count_and_print(a: String, b: String) {
    println!("{}", number(&mut vec![&a, &b]));
    let pair = vec![a, b];
}

fn count_after(books: &Vec<&String>, size: usize) -> usize {
    books.len() + size
}

fn count_later(a: String, b: String) {
    let answer = count_after(&vec![&a, &b], {
        let more = vec![&b];
        more.len()
    });
    let pair = vec![a, b];
}

fn same_pages(a: String, b: String) {
    let answer = vec![&a].starts_with(&mut vec![&b]);
    let pair = vec![a, b];
}

fn clear_mut(mut books: Vec<&String>) {
    (&mut books).reverse();
    let count = books.len();
}
