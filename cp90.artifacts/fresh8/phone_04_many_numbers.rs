use std::collections::HashMap;

fn add_number(book: &mut HashMap<String, Vec<String>>, name: &str, number: &str) {
    let numbers = book.entry(name.to_string()).or_insert_with(Vec::new);
    numbers.push(number.to_string());
}

fn main() {
    let mut book = HashMap::new();
    add_number(&mut book, "Tom", "100");
    add_number(&mut book, "Tom", "200");
    add_number(&mut book, "Eva", "300");

    for (name, numbers) in &book {
        println!("{} has {} numbers", name, numbers.len());
        for number in numbers {
            println!("  {}", number);
        }
    }
}
