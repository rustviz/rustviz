fn main() {
    let sentence = String::from("the quick brown fox jumped over it");
    let mut words: Vec<&str> = sentence.split(' ').collect();

    let mut longest = words[0];
    for word in &words {
        if word.len() > longest.len() {
            longest = word;
        }
    }
    println!("Longest word: {}", longest);

    words.sort();
    println!("Alphabetical: {:?}", words);
    println!("Still the longest: {}", longest);
}
