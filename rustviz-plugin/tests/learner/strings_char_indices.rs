fn find_vowel(word: &str) -> Option<usize> {
    for (i, letter) in word.char_indices() {
        if "aeiou".contains(letter) {
            return Some(i);
        }
    }
    None
}

fn main() {
    let word = String::from("sky blue");
    let place = find_vowel(&word);
    let tail = match place {
        Some(i) => &word[i..],
        None => &word,
    };
    println!("{tail}");
}
