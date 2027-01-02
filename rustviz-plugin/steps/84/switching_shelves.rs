#![allow(unused)]

fn change_places(a: String, b: String) {
    let mut left = vec![&a];
    let mut right = vec![&b];
    std::mem::swap(&mut left, &mut right);
    println!("{left:?}");
    let saved = vec![a, b];
}

fn first_book(a: String, b: String) {
    let mut left = vec![&a];
    let mut right = vec![&b];
    std::mem::swap(&mut left, &mut right);
    let book = left[0];
    println!("{book}");
}

fn one_shelf(mut a: String) {
    let mut books = vec![&a];
    let other = std::mem::take(&mut books);
    println!("{other:?}");
    a.clear();
}

fn new_shelf(mut a: String, mut b: String) {
    let mut books = vec![&a];
    let other = std::mem::replace(&mut books, vec![&b]);
    println!("{other:?}");
    a.clear();
    b.clear();
}

fn place_a_book(a: String, b: String, ready: bool) {
    let mut left = vec![&a];
    let mut right = vec![&b];
    if ready {
        std::mem::swap(&mut left, &mut right);
    }
    println!("{left:?}");
}

fn changing_labels(a: String, b: String) {
    let mut first = Some(&a);
    let mut last = Some(&b);
    std::mem::swap(&mut first, &mut last);
    println!("{first:?} {last:?}");
}

fn keep_the_longer(a: String, b: String) {
    let left = vec![&a];
    let right = vec![&b];
    let books = std::cmp::max(left, right);
    println!("{books:?}");
    let saved = vec![a, b];
}

fn save_number(n: i32) -> usize {
    let row = std::slice::from_ref(&n);
    row.len()
}

fn sign(n: &i32) -> &[i32] {
    std::slice::from_ref(n)
}

fn letters(mut page: String) {
    let bytes = page.as_bytes();
    println!("{bytes:?}");
    page.clear();
}

fn before_after(mut page: String) {
    let bytes = str::as_bytes(&page);
    println!("{bytes:?}");
    page.clear();
}

fn search(text: &str, name: &str) -> bool {
    text.trim_start_matches(name).ends_with("!") || text.contains(name)
}

fn words(text: String, other: &str) -> String {
    text.to_uppercase().replace("TEA", other)
}

fn slice_labels(a: String, b: String) {
    let list = vec![&a, &b];
    let labels = list.as_slice();
    println!("{labels:?}");
    let kept = vec![a, b];
}

fn print_length(a: String, b: String) -> bool {
    let list = vec![&a, &b];
    list.as_slice().len() > 2
}
