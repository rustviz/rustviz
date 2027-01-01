#![allow(unused)]
use std::vec as books;

#[derive(Clone)]
struct Ticket(String);

fn pair(a: String, b: String) -> (Vec<String>, Vec<String>) {
    (vec![a], vec![b])
}

fn positions(mut n: i32, d: i32) -> Vec<i32> {
    books![
        n,
        { n = 7; n },
        (3),
        -4,
        { 5 },
        1 / d,
    ]
}

fn grouped(n: usize) -> Vec<usize> {
    ((::std::r#vec /* list */ ! (
        n,
        (1 + 1),
    )
    ))
}

fn mixed(a: String, b: String) {
    let first = vec![Some(Box::new(Ticket(a))), None];
    let last = vec![Some(Box::new(Ticket(b))); 2];
    let boxes = vec![first, last, vec![]];
}

fn assign(mut shelf: Vec<String>, a: String) {
    shelf = vec![a, String::new()];
    let dest = &mut shelf;
    *dest = vec![String::from("Spring"); 1];
    vec![shelf];
}

fn named(x: &String) -> usize {
    x.len()
}

fn lengths(book: String) {
    let v = vec![named(&book), book.len()];
    let labels = vec![format!("{book}"); v.len() + 1];
    let shelf = vec![book.clone(), book];
    println!("{shelf:?}");
}

fn zero_size(mut n: i32) {
    let v = vec![(), { n = 2; }, n = 3, println!("{n}")];
    let w = vec![(); 0];
}

fn dynamic(s: String, n: usize) -> Vec<String> {
    vec![s; n]
}

fn readable_counts(s: String) {
    let labels = vec![s; { 0x2_usize }];
    let empty = vec![9; 0];
    let single = vec![3; 1];
    let bytes = vec![0u8; 3];
}

fn from_calls(a: String) -> (Vec<String>, Vec<usize>) {
    let first = vec![format!("{a}"), format!("{}", a.len())];
    let second = vec![first.len(), a.len()];
    (first, second)
}

fn following(a: String, b: String) {
    let left = vec![a, b];
    let n = left.len();
}
