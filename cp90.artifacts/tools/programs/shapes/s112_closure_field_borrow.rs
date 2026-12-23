struct Counter {
    hits: u32,
    label: String,
}

fn count(mut counter: Counter, words: Vec<String>) {
    let label = &counter.label;
    let mut add = |word: &String| {
        if word == label {
            counter.hits += 1;
        }
    };
    for word in &words {
        add(word);
    }
    println!("{} hits", counter.hits);
}
