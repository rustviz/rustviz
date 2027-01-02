#![allow(unused)]
use std::assert_eq as same;

fn change(mut title: String, copy: String) {
    assert_eq!(title, copy);
    title.clear();
    println!("{copy}");
}

fn repeated(title: String) {
    assert_eq!(title, title);
    println!("{title}");
}

fn same_number(left: i32, right: i32) {
    assert_eq!(left, right);
}

fn same_after_copy(word: String) {
    same!(word, word.clone());
}

fn many_lines(a: String, b: &str) {
    assert_eq!(
        a,
        b.trim()
    );
}

fn two_labels(left: &String, right: &String) {
    assert_eq!(left, right);
}

fn first_name(names: Vec<String>, name: String) {
    assert_eq!(names[0], name);
}

fn new_name(name: String) {
    assert_ne!(name, "Ada");
}

fn compare_words(mut a: String, b: String) {
    let s = &a;
    assert_eq!(s, &b);
    a.clear();
}

fn date_and_time(today: bool, open: bool) {
    assert_eq!(today && open, true);
    assert_ne!(today || open, false);
}

fn inside_a_test(left: i32, right: i32) {
    let small = left < 4 && { assert_eq!(right, 0); true };
    println!("{small}");
}

fn check_a_sum(score: i32) {
    assert_eq!(2 + 1, score + 2);
}

fn print_afterwards(title: String) {
    assert_eq!(title.trim(), "Rust");
    println!("{title}");
}

fn in_a_list(a: String, b: String) {
    assert_eq!(vec![a], vec![b]);
}

fn on_a_card(a: String, b: String) {
    assert_eq!(format!("{a}"), b);
}
