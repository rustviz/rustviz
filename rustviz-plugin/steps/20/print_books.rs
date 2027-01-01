#![allow(unused)]

fn last_score(mut scores: Vec<i32>) {
    println!("{:?}", scores.pop());
}

fn last_title(mut titles: Vec<String>) {
    println!("{:?}", titles.pop());
}

fn show_both(a: String, b: String) {
    println!("{0} {1} {0}", a.clone(), b.clone());
}

fn message(a: String, b: String) -> String {
    format!("{} {}", a.clone(), b.clone())
}

fn hand_over(a: String, b: String) -> Vec<String> {
    vec![format!("{}", a.clone()), b, a]
}

fn print_one(a: String, b: String) {
    let mut titles = vec![&a, &b];
    println!("{:?}", titles.pop());
    let books = vec![a, b];
}

fn print_copy(a: String, b: String) {
    let titles = vec![&a, &b];
    println!("{:?}", titles.clone());
    let books = vec![a, b];
}

fn waiting(a: String, b: String) {
    let mut titles = vec![&a, &b];
    println!(
        "{:?} {}",
        titles.pop(),
        count({
            let left = titles.len();
            left
        })
    );
    let books = vec![a, b];
}

fn count(n: usize) -> usize {
    n
}

fn editions(book: String, mut scores: Vec<i32>) {
    println!("{} {:?} {book}", book.clone(), scores.pop());
}
