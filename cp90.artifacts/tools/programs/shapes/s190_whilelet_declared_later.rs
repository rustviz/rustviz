fn first_long(mut words: Vec<String>) -> String {
    let answer;
    while let Some(word) = words.pop() {
        if word.len() > 5 {
            return word;
        }
    }
    answer = String::from("none");
    println!("{answer}");
    answer
}
