use std::cell::RefCell;

fn main() {
    let words = RefCell::new(vec![String::from("a"), String::new()]);
    while let Some(word) = words.borrow_mut().pop() {
        if word.is_empty() {
            println!("skip");
            continue;
        }
        if word.len() > 3 {
            println!("{word}");
        }
    }
    println!("{}", words.borrow().len());
}
