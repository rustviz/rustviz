fn count_words(text: String) -> (String, usize) {
    let count = text.split_whitespace().count();
    (text, count)
}

fn main() {
    let sentence = String::from("the cat sat on the mat");
    let (sentence, count) = count_words(sentence);
    println!("'{}' has {} words", sentence, count);

    let other = String::from("two words");
    let result = count_words(other);
    println!("'{}' has {} words", result.0, result.1);
}
