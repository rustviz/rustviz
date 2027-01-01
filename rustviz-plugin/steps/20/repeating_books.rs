#![allow(unused)]

#[derive(Clone)]
struct Book {
    title: String,
}

#[derive(Clone, Copy)]
struct Ticket(u32);

fn shelves(row: Vec<String>) {
    let library = vec![row; 3];
}

fn grid() {
    let rows = vec![vec![0; 3]; 3];
}

fn tickets(ticket: Ticket) {
    let seats = vec![ticket; 3];
    let spare = ticket;
}

fn blank_books(book: Book, count: usize) {
    let volumes = vec![book; count];
}

fn choices(title: Option<String>, page: Box<String>) {
    let titles = vec![title; 4];
    let copies = vec![page; 2];
}

fn titles(name: String) {
    let labels = vec![&name; 3];
    let readers = vec![labels; 2];
    println!("{readers:?}");
}

fn names(message: String, size: usize) {
    let words = vec![message; size];
    let numbers = vec![5; size];
}

fn lengths(count: usize, n: i32) {
    let lengths = vec![n; count];
    let bytes = vec![3_u8; 4];
    let empty = vec![(); 5];
}

fn books(first: Book, second: Book, third: Book) {
    let shelf = vec![first; 3];
    let one = vec![second; 1];
    let none = vec![third; 0];
}

fn bookmarks(page: Option<Box<String>>, count: usize) {
    let pages = vec![page; count];
}

fn pairs(n: (i32, i32), p: (i32, String)) {
    let lengths = vec![n; 3];
    let titles = vec![p; 3];
}

fn zeros() {
    let pages = vec![0; 3];
    let scores = vec![7; 3];
    let letters = vec!['a'; 2];
}

fn library(shelf: Vec<String>) -> Vec<Vec<String>> {
    vec![shelf; 3]
}

fn new_title(name: String) {
    let copies = vec![Box::new(name); 3];
}

fn latest(mut row: Vec<String>) {
    let copies = vec![row; {
        row = vec![];
        3
    }];
    let current = row;
}
