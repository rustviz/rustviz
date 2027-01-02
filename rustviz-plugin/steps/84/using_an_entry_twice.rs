#![allow(unused)]

fn still_reading(mut red: String, mut blue: String) {
    let mut entry = Some(&red);
    let first = entry.unwrap();
    entry = Some(&blue);
    let second = entry.unwrap();
    println!("{first}");
    println!("{second}");
    red.clear();
    blue.clear();
}

fn finished_reading(mut red: String, mut blue: String) {
    let mut entry = Some(&red);
    let first = entry.unwrap();
    println!("{first}");
    entry = Some(&blue);
    let second = entry.unwrap();
    red.clear();
    println!("{second}");
    blue.clear();
}

fn second_first(mut red: String, mut blue: String) {
    let mut entry = Some(&red);
    let first = entry.unwrap();
    entry = Some(&blue);
    let second = entry.unwrap();
    println!("{second}");
    println!("{first}");
    red.clear();
    blue.clear();
}

fn an_earlier_option(mut red: String, mut blue: String) {
    let mut entry = Some(&red);
    let old = entry;
    entry = Some(&blue);
    let first = old.unwrap();
    println!("{first}");
    red.clear();
    blue.clear();
}

fn reading_the_old_option(mut red: String, mut blue: String) {
    let mut entry = Some(&red);
    let old = entry;
    entry = Some(&blue);
    let next = entry.unwrap();
    println!("{old:?}");
    println!("{next}");
    red.clear();
    blue.clear();
}

fn an_unrelated_borrow(mut red: String, mut blue: String) {
    let mut entry = Some(&red);
    let title = &red;
    entry = Some(&blue);
    let next = entry.unwrap();
    println!("{title}");
    red.clear();
    println!("{next}");
    blue.clear();
}

fn using_a_copy(mut red: String, mut blue: String) {
    let title = &red;
    let mut entry = Some(title);
    entry = Some(&blue);
    let next = entry.unwrap();
    println!("{title}");
    println!("{next}");
    red.clear();
    blue.clear();
}

fn main() {
    still_reading(String::new(), String::new());
    finished_reading(String::new(), String::new());
}
