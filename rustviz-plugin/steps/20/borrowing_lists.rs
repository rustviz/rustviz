#![allow(unused)]

fn count(books: &Vec<String>) -> usize {
    books.len()
}

fn add(books: &mut Vec<String>, a: String) {
    books.push(a);
}

fn divide(a: &Vec<String>, b: &Vec<String>) -> bool {
    a == b
}

fn weaken(a: String, b: String) {
    let books = count(&mut vec![a, b]);
}

fn copy_a_list(a: String, b: String) {
    let books = (&vec![a, b]).clone();
}

fn clear_books(a: String, b: String) {
    (&mut vec![a, b]).clear();
}

fn add_last(a: String, b: String) {
    add(&mut vec![a], b);
}

fn compare_lists(a: String, b: String) {
    let old = divide(&vec![a], &vec![b]);
}

fn compare_before(a: String, b: String) {
    let old = &vec![a] < &vec![b];
}

fn search(a: String, b: String) {
    let names = vec![a];
    let first = names.starts_with(&vec![b]);
}

fn search_mut(a: String, b: String) {
    let names = vec![a];
    let first = names.starts_with(&mut vec![b]);
}

fn comparing(a: String, b: String) {
    let same = &vec![&a] == &vec![&b];
    let shelf = vec![a, b];
}

fn before(a: String, b: String) {
    let same = &vec![&a] < &vec![&b];
    let shelf = vec![a, b];
}

fn change(a: String, b: String) {
    let same = &mut vec![a] == &mut vec![b];
}

fn change_before(a: String, b: String) {
    let same = &mut vec![a] < &mut vec![b];
}

fn display(a: String, b: String) {
    let mut books = vec![a];
    books.append(&mut vec![b]);
    println!("{books:?}");
}

fn compare_shelves(a: String, b: String) {
    let answer = vec![&a].starts_with(&vec![&b]);
    let shelf = vec![a, b];
}

fn with_suffix(mut a: String, b: String) {
    a.push_str(&b.clone());
    let pair = vec![a, b];
}

fn with_mut_suffix(mut a: String, b: String) {
    a.push_str(&mut b.clone());
    let pair = vec![a, b];
}

fn reverse(a: String, b: String) {
    (&mut vec![a, b]).reverse();
}

fn two_names(a: String, b: String) {
    let first = (&vec![a, b]).is_empty();
}

fn title(a: String) {
    let n = count(&(vec![a, String::from("Oak")]));
}

fn list_in_call(a: String) {
    let result = vec![count(&vec![a]), 1];
}

fn order(a: String, b: String) {
    let old = divide(&vec![a], &vec![b]);
}

fn count_each(a: String, b: String) {
    println!("{} {}", count(&vec![a]), count(&vec![b]));
}
