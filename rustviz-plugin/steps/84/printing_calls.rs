#![allow(unused)]

fn add(a: i32, b: i32) -> i32 {
    a + b
}

fn pages(name: &str) -> usize {
    name.len()
}

fn label(title: &str) -> String {
    title.to_string()
}

fn read(book: String) -> bool {
    !book.is_empty()
}

fn page_count(name: String) {
    println!("{} pages", pages(&name));
}

fn read_it(name: String) {
    println!("{}", read(name));
}

fn two_calls(a: i32, b: i32) {
    println!("{} {}", add(a, b), add(b, a));
}

fn call_inside_a_call(a: i32, b: i32) {
    println!("{}", add(add(a, b), 1));
}

fn borrowed_then_read(name: String) {
    println!("{} {}", name, pages(&name));
}

fn numbered_book(name: String) {
    println!("{} {}", label(&name), name.len());
}

fn two_books(name: String) {
    println!("{} {}", label(&name), name.clone());
}

fn length_of_a_label(name: String) {
    println!("{}", label(&name).len());
}

fn repeated(name: String) {
    println!("{0} {0}", pages(&name));
}

fn new_message(name: String) {
    println!("{}", format!("Hello, {name}"));
}

fn page_number(ready: bool, a: i32, b: i32) {
    println!("{}", add(if ready { a } else { b }, 1));
}

fn choose_the_second_input(ready: bool, a: i32, b: i32) {
    println!("{} {}", a, add(1, if ready { a } else { b }));
}

fn match_pages(ready: bool, a: i32, b: i32) {
    println!("{}", add(match ready {
        true => a,
        false => b,
    }, 1));
}

fn print_if_ready(ready: bool, name: String) {
    if ready && !name.is_empty() {
        println!("{}", pages(&name));
    } else if !ready || name.is_empty() {
        println!("{}", name.len());
    }
}
