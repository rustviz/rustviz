fn first_big(mut words: Vec<String>) -> Vec<String> {
    let mut index = 0;
    let big = loop {
        if index == words.len() {
            break "none";
        }
        if words[index].len() > 4 {
            break &words[index];
        }
        index += 1;
    };
    println!("{big}");
    words.clear();
    words
}
