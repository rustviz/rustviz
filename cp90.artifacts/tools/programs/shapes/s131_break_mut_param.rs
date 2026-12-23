fn mark_first(words: &mut Vec<String>) {
    for word in words.iter_mut() {
        if word.starts_with('a') {
            word.push('*');
            break;
        }
    }
    words.push(String::from("end"));
    println!("{} words", words.len());
}
