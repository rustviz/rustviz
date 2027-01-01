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
