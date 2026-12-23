use std::collections::HashMap;

fn count_letters(text: &str) -> HashMap<char, usize> {
    let mut frequencies = HashMap::new();
    for letter in text.chars() {
        if letter == ' ' {
            continue;
        }
        *frequencies.entry(letter).or_insert(0) += 1;
    }
    frequencies
}

fn main() {
    let text = String::from("hello world");
    let frequencies = count_letters(&text);

    let mut sorted: Vec<_> = frequencies.iter().collect();
    sorted.sort();
    for (letter, count) in sorted {
        println!("{} appears {} times", letter, count);
    }
    println!("Text was: {}", text);
}
