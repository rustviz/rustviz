fn reverse_words(input: &str) -> String {
    let mut words: Vec<&str> = input.split_whitespace().collect();
    words.reverse();
    words.join(" ")
}

fn main() {
    let original = String::from("one two three");
    let reversed = reverse_words(&original);

    if original == reversed {
        println!("Nothing changed");
    } else {
        println!("{} -> {}", original, reversed);
    }

    let combined = original + " / " + &reversed;
    println!("{}", combined);
}
