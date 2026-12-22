fn finish_word(word: &mut String, words: &mut Vec<String>) -> bool {
    if word.is_empty() {
        return false;
    }
    let done = std::mem::take(word);
    words.push(done);
    true
}

fn main() {
    let mut words = Vec::new();
    let mut word = String::new();
    for letter in "hi you".chars() {
        if letter == ' ' {
            finish_word(&mut word, &mut words);
        } else {
            word.push(letter);
        }
    }
    let last = finish_word(&mut word, &mut words);
    println!("{words:?} {last}");
}
