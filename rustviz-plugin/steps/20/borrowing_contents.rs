#![allow(unused)]

fn add_surname(mut first: String, last: String) {
    first.push_str(&last);
    let names = vec![first, last];
}

fn make_label(first: String, last: String) {
    let full = first + &last;
    let names = vec![full, last];
}

fn guest_list(a: String, b: String) {
    let mut books = vec![a, b];
    books.reverse();
    books.sort();
    let chosen = books.pop();
}

fn sort_titles(a: String, b: String) {
    let mut books = vec![&a, &b];
    books.reverse();
    books.sort();
    let shelf = vec![a, b];
}

fn find(books: Vec<String>, page: String) -> bool {
    books.contains(&page)
}

fn prefix(a: String, b: String) {
    let names = vec![&a];
    let other = vec![&b];
    let found = names.starts_with(&other);
    let books = vec![a, b];
}

fn show_title(mut name: String, book: String) {
    let title = &book;
    name.push_str(title);
    let shelf = vec![name, book];
}

fn same_pages(books: &Vec<String>, page: &String) {
    let found = books.contains(page);
    let complete = books.starts_with(books);
}

fn extend(a: &mut String, b: &mut String) {
    a.push_str(b);
    b.push('!');
}

fn last_name(first: String, last: &String) -> String {
    first + last
}

fn update(mut a: String, b: String) {
    a += &b;
    println!("{a} {b}");
}

fn duplicate(mut word: String) {
    word.push_str(&word.clone());
}

fn extra_copy(a: String, b: String) {
    let longer = a.clone() + &b.clone();
    let all = vec![a, b, longer];
}

fn in_place(a: String, b: String) {
    vec![a, b].reverse();
}

fn ordered(pages: &mut Vec<i32>) {
    pages.reverse();
    pages.sort();
}

fn find_page(book: String, other: String) {
    let found = vec![book].contains(&other);
    let spare = other;
}

fn print_name(a: String, b: String) {
    println!("{}", a + &b);
}

fn measure(s: &str) -> usize {
    s.len()
}

fn read(t: String) {
    let n = measure(&t);
    let book = t;
}
