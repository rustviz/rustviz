#![allow(unused)]

struct Book {
    title: String,
}

fn shelves(a: String, b: String) {
    let shelf = vec![a, b];
    let size = shelf.len();
    println!("{size}");
}

fn scores(points: i32) {
    let scores = vec![1, points, points, 4];
    println!("{points} {scores:?}");
}

fn title() -> String {
    String::from("The Sea")
}

fn books(old: String) -> Vec<Book> {
    vec![
        Book { title: old },
        Book { title: title() },
    ]
}

fn deliver(books: Vec<String>) {}

fn send() {
    deliver(vec![String::from("Art"), title()]);
}

fn rows(first: i32, last: i32) {
    let table = vec![
        vec![first, 2],
        vec![3, last],
    ];
    println!("{table:?}");
}

fn repeat(word: String) {
    let labels = vec![word; 3];
}

fn zero(word: String) {
    let labels = vec![word; 0];
}

fn copies(points: i32, count: usize) {
    let scores = vec![points; count];
    println!("{points}");
}

fn add_a_book(a: String, b: String) {
    let mut v = vec![&a];
    v.push(&b);
    let n = v.len();
    let first = a;
    let second = b;
}

fn two_books(a: String, b: String) {
    let books = vec![&a, &b];
    let shelf = books;
    let size = shelf.len();
    let first = a;
    let second = b;
}

fn later_element(a: String, b: String) {
    let books = vec![
        &a,
        {
            let size = b.len();
            &b
        },
    ];
}

fn mutable_books(mut a: String, mut b: String) {
    let mut books = vec![&mut a, &mut b];
    books.clear();
    let first = a;
    let second = b;
}

fn take_one(a: String, b: String) {
    let mut books = vec![&a];
    let last = books.pop();
    books.push(&b);
    println!("{last:?}");
    let first = a;
    let second = b;
}

fn names(name: &str) {
    let titles = vec!["The Sea", name, "By the Fire"];
    println!("{titles:?}");
}

fn compare_titles(first: String, second: String) {
    let same = first == second;
    let books = vec![first, second];
    println!("{same} {:?}", books.len() + 1);
}

fn display_titles(a: String, b: String) {
    println!("{:?} {:?}", vec![&a], vec![&b]);
    let titles = vec![a, b];
}

fn show_last(a: String, b: String) {
    let mut titles = vec![&a, &b];
    println!("{:?}", titles.pop());
    let books = vec![a, b];
}

fn next_edition(book: String) -> String {
    format!("{} {}", book.clone(), book.len() + 1)
}

fn temporary_list(a: String, b: String) {
    let last = vec![&a, &b].pop();
    let present = last.is_some();
    let books = vec![a, b];
}

fn count_colors() {
    let n = vec!["red", "blue", "green"].len();
    println!("{n}");
}

fn best_book(a: String, b: String) {
    let mut best = Some(&a);
    best = Some(&b);
    println!("{best:?}");
    let shelf = vec![a, b];
}

fn take_two(a: String, b: String) {
    let mut names = vec![&a, &b];
    let mut last = names.pop();
    last = names.pop();
    println!("{last:?}");
    let shelf = vec![a, b];
}

fn library(row: Vec<String>) {
    let shelves = vec![row; 3];
}

fn grid() {
    let rows = vec![vec![0; 3]; 3];
    println!("{rows:?}");
}

fn table() {
    let rows = vec![vec![1, 2, 3], vec![4, 5, 6], vec![7, 8, 9]];
    println!("{rows:?}");
}

fn pages() {
    let numbers = vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20];
}

fn sort_titles(a: String, b: String) {
    let mut books = vec![&a, &b];
    books.sort();
    let shelf = vec![a, b];
}

fn find(books: Vec<String>, book: String) -> bool {
    books.contains(&book)
}

fn add_surname(mut first: String, last: String) {
    first.push_str(&last);
    let names = vec![first, last];
}

fn make_label(first: String, last: &String) -> String {
    first + last
}

fn same_book(a: &String, b: &String) -> bool {
    a == b
}

fn compare_references(a: String, b: String) {
    let first = &a;
    let other = &b;
    let same = first == other;
    let titles = vec![a, b];
}

fn blue_cover(title: String) {
    let blue = title == "Blue";
    let books = vec![title];
}

fn earlier_title(a: String, b: String) {
    let first = &a;
    let other = &b;
    let before = first < other;
    let book = b;
    println!("{first}");
    let next = a;
}

fn show(books: &Vec<String>) {
    println!("{books:?}");
}

fn show_books(a: String, b: String) {
    show(&vec![a, b]);
}

fn count_titles(books: &Vec<&String>) -> usize {
    books.len()
}

fn lend_titles(a: String, b: String) {
    let count = count_titles(&vec![&a, &b]);
    let titles = vec![a, b];
}

fn add_books(mut books: Vec<String>, a: String, b: String) {
    books.append(&mut vec![a, b]);
}

fn page_number() {
    println!("{}", 7);
}

fn show_titles(a: String, b: String) {
    println!("{} {:?} {}", "Titles", vec![&a, &b], 2);
    let books = vec![a, b];
}

fn first_number() {
    let v = vec![1, 2, 3];
    let first = &v[0];
    println!("{first}");
}

fn borrow_a_title() {
    let titles = vec![String::from("Summer"), String::from("Autumn")];
    let i = 1;
    let book = &titles[i];
    println!("{book}");
}

fn price_label() {
    let label = String::from("$12");
    let price = &label[1..];
    println!("{price}");
}

fn borrow_book(book: &String) -> &String {
    book
}

fn returned_reference(book: String) {
    let books = vec![borrow_book(&book)];
    let count = books.len();
    let sold = book;
}

fn choose_book(use_red: bool, red: String, blue: String) {
    let books = if use_red { vec![red] } else { vec![blue] };
    let first = &books[0];
    println!("{first}");
}

fn show_list(show: bool, red: String, blue: String) {
    let books = vec![&red, &blue];
    if show {
        println!("{books:?}");
    }
    let sold = vec![red, blue];
}

fn page_count(long: bool) -> usize {
    if long { vec![1, 2, 3].len() } else { vec![4].len() }
}

fn print_a_list(show: bool, book: String) {
    if show {
        println!("{:?}", vec![book]);
    }
}
