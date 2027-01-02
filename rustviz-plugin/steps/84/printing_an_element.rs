#![allow(unused)]
fn first_score(scores: Vec<i32>) {
    println!("{}", scores[0]);
}
fn score_and_rank(scores: Vec<i32>, rank: usize) {
    println!("{} {}", scores[rank], rank);
}
fn last_score(scores: Vec<i32>) {
    println!("{}", scores[scores.len() - 1]);
}
fn current_title(books: Vec<String>) {
    println!("{}", books[0]);
}
fn two_titles(books: Vec<String>) {
    println!("{} {}", books[0], books[1]);
}
fn first_title(red: String, blue: String) {
    let books = vec![&red, &blue];
    println!("{}", books[0]);
}
fn show_both(red: String, blue: String) {
    let books = vec![&red, &blue];
    println!("{} {}", books[0], books[1]);
}
fn by_address(books: Vec<String>) {
    println!("{}", &books[0]);
}
fn point_at_score(scores: Vec<i32>) {
    println!("{}", &scores[0]);
}

fn pick_a_page(red: String, blue: String, ready: bool) {
    let names = vec![&red, &blue];
    if ready && !names.is_empty() {
        println!("Title: {}", names[0]);
    }
}

fn last_name(mut names: Vec<String>) {
    println!("{}", names[names.len() - 1]);
    names.clear();
}

fn next_book(red: String, blue: String, end: usize) {
    let mut books = vec![&red, &blue];
    println!(
        "{} {}",
        books[0],
        books[end - 1]
    );
    books.clear();
}

fn from_a_list(scores: &Vec<i32>) {
    println!("{}", scores[1]);
}
