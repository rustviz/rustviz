#![allow(unused, dropping_references, dropping_copy_types)]

use std::mem::drop as finish;

fn hand_back(s: String) {
    drop(s);
}

fn early(flag: bool, book: String) {
    if flag { drop(book); }
}

fn return_on_time(flag: bool, book: String) -> bool {
    flag && { drop(book); true }
}

fn the_other_day(flag: bool, book: String) {
    let open = flag || { std::mem::drop(book); false };
    println!("{open}");
}

fn start_again(mut name: String) {
    drop(name);
    name = String::from("Tea");
    println!("{name}");
}

fn a_new_book(mut book: String, late: bool, other: String) {
    if late { drop(book); }
    book = other;
    println!("{book}");
}

fn same_title(mut name: String) {
    let title = &name;
    drop(title);
    println!("{title}");
    name.clear();
}

fn once(mut name: String) {
    let title = &name;
    drop(title);
    name.clear();
}

fn after_a_list(mut name: String) {
    let labels = vec![&name];
    drop(labels);
    name.clear();
}

fn borrow_a_page(mut name: String) {
    let page = &mut name;
    drop(page);
    name.clear();
}

fn same_number(score: i32) -> i32 {
    drop(score);
    score
}

fn selected_book(ready: bool, old: String, new: String) {
    drop(if ready {old} else {new});
}

fn with_a_name(book: String) {
    std::mem::drop::<String>(book);
}

fn discard(book: String) {
    finish(book);
}

fn first_step(name: String) {
    drop(String::from("new"));
    let copy = name;
}
