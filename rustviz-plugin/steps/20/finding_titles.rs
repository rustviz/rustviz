#![allow(unused)]

fn find_by_address(books: Vec<&String>, b: String) {
    let old = books.contains(&&b);
    let after = b;
}

fn print_search(books: Vec<&str>) {
    let old = books.contains(&"Thorn");
    println!("{}", old);
}

fn find_a_word(books: Vec<&str>, b: &str) {
    let old = books.contains(&b);
}

fn later(a: String, b: String) {
    let first = &a;
    let last = &b;
    let before = first < last;
    let other = b;
    println!("{}", first);
    let title = a;
}

fn several_results(a: String, b: String) {
    let first = &a;
    let last = &b;
    let both = vec![first == last, first < last, first > last];
    let words = vec![a, b];
}

fn borrowed_lists(a: String, b: String) {
    let left = vec![&a];
    let right = vec![&b];
    let first = &left;
    let last = &right;
    let before = first < last;
    let titles = vec![a, b];
}

fn before_by_address(a: String, b: String) {
    let both = &a < &b;
    let words = vec![a, b];
}

fn two_mutable_addresses(mut a: String, mut b: String) {
    let both = &mut a == &mut b;
    let words = vec![a, b];
}

fn both_mutable(mut a: String, mut b: String) {
    let first = &mut a;
    let last = &mut b;
    let both = first == last;
    let titles = vec![a, b];
}

fn grouped_title(a: &str) -> bool {
    a == ("Title")
}

fn matching_text(a: String) -> bool {
    a == ("Leaf")
}

fn grouped_name(a: String) {
    let title = "Leaf";
    let same = a == (title);
    let words = vec![a];
}

fn search_again(books: Vec<&String>, a: String) {
    let title = &a;
    let old = books.contains(&title);
    let newer = books.contains(&&a);
    let text = a;
}

fn compare_lists_by_address(a: String, b: String) {
    let left = vec![&a];
    let right = vec![&b];
    let same = &left == &right;
    let titles = vec![a, b];
}

fn borrow_across_block(a: String, b: String) {
    let same = &a == {
        let label = String::from("Book");
        &b
    };
    let titles = vec![a, b];
}
