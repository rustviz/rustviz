fn is_vowel(letter: char) -> bool {
    matches!(letter, 'a' | 'e' | 'i' | 'o' | 'u')
}

fn main() {
    let sentence = String::from("Rust is quite friendly");
    let mut vowels = 0;
    let mut consonants = 0;

    for letter in sentence.to_lowercase().chars() {
        if !letter.is_alphabetic() {
            continue;
        }
        if is_vowel(letter) {
            vowels += 1;
        } else {
            consonants += 1;
        }
    }

    println!("sentence: {}", sentence);
    println!("{} vowels, {} consonants", vowels, consonants);
}
