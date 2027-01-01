#![allow(unused)]

fn show_books(a: String, b: String) {
    println!("{:?}", vec![a, b]);
}

fn two_lists(a: String, b: String) {
    println!("{:?} {:?}", vec![&a], vec![&b]);
    let books = vec![a, b];
}

fn number_of_books(a: String, b: String) {
    println!("{} {:?}", a.clone(), vec![b]);
}

fn show_names(a: String, b: String) {
    println!("{:?} {}", vec![&a, &b], a.len());
    let names = vec![a, b];
}

fn two_editions(a: String, b: String, n: usize) {
    println!(
        "{:?}, {:?}",
        vec![a; n],
        vec![b; 0],
    );
}

fn book_pairs(a: String, b: String) {
    println!("{:?}", (a, b));
}

fn show_ticket(number: usize) {
    println!("{:?}", Some(number));
}

fn show_title(name: String) {
    println!("{:?}", Some(name));
}

fn bookcase(a: String, b: String) {
    println!("{:?}", vec![vec![a], vec![b]]);
}

fn borrowed_bookcase(a: String, b: String) {
    println!("{:?}", Some(vec![&a, &b]));
    let shelf = vec![a, b];
}

fn price(n: u32) -> u32 {
    n
}

fn waiting(mut book: String, other: String) {
    println!(
        "{:?} {}",
        vec![&book, &other],
        price({
            let cents = 50;
            cents
        }),
    );
    book.clear();
}

fn display(a: String, b: String) -> String {
    format!("{:?}", vec![a, b])
}

fn two_scores(n: i32, mut v: Vec<i32>) {
    println!("{:?} {} {:?} {}", v.pop(), n + 1, Some(n), v.len());
}

fn calculated_list(n: usize) {
    println!("{:?}", vec![n + 1, n + 2]);
}

fn combine(a: String, b: String) {
    println!("{:?}", vec![a.clone(), b.clone()]);
    let shelf = vec![a, b];
}

fn summary(a: String, b: String) {
    println!("{}", format!("{:?}", vec![a, b]));
}

fn revise(mut a: String, mut b: String) {
    println!("{:?}", vec![&mut a, &mut b]);
    a.clear();
    b.clear();
}

fn editions(a: String, b: String) {
    println!("{:?}", vec![format!("{a}"), format!("{}", b)]);
}

fn borrowed_pair(a: String, b: String) {
    println!("{:?}", (&a, &b));
    let names = vec![a, b];
}
