use std::fmt::Display;

fn show_all<T: Display>(title: &str, items: &[T]) {
    println!("{}:", title);
    for item in items {
        println!("  {}", item);
    }
}

fn show_pair<A: Display, B: Display>(a: A, b: B) {
    println!("({}, {})", a, b);
}

fn main() {
    let numbers = vec![1, 2, 3];
    let words = vec![String::from("one"), String::from("two")];
    show_all("numbers", &numbers);
    show_all("words", &words);

    let name = String::from("Zoe");
    let age = 12;
    show_pair(name, age);
    println!("age is still {}", age);
}
