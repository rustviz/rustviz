fn guess(answer: &str, word: &str, tries: u32) -> bool {
    if answer.is_empty() || tries == 0 {
        return false;
    } else if answer == word && tries > 0 {
        println!("You got it!");
        true
    } else {
        println!("Try another word.");
        false
    }
}

fn main() {
    let win = guess("pear", "apple", 2);
    println!("Winner? {win}");
}
