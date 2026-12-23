fn fizzbuzz(number: u32) -> String {
    let mut word = String::new();
    if number % 3 == 0 {
        word.push_str("Fizz");
    }
    if number % 5 == 0 {
        word.push_str("Buzz");
    }
    if word.is_empty() {
        word = number.to_string();
    }
    word
}

fn main() {
    let mut all = String::new();
    for number in 1..=15 {
        let word = fizzbuzz(number);
        all += &word;
        all += " ";
    }
    let line = all.trim_end();
    println!("{}", line);
}
