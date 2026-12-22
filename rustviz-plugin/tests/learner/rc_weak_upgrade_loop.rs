use std::rc::{Rc, Weak};

fn main() {
    let first = Rc::new(String::from("a"));
    let links: Vec<Weak<String>> = vec![Rc::downgrade(&first), Weak::new()];
    for link in &links {
        let Some(text) = link.upgrade() else {
            println!("gone");
            continue;
        };
        println!("{text}");
    }
    println!("{first}");
}
