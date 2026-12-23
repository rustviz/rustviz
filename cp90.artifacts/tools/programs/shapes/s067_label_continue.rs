fn main() {
    let words = ["sky", "tree", "fly"];
    let mut plain = Vec::new();
    'words: for word in words {
        for letter in word.chars() {
            if letter == 'e' {
                continue 'words;
            }
        }
        plain.push(word);
    }
    println!("{plain:?}");
}
