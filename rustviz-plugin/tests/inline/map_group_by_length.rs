use std::collections::HashMap;

fn group_by_length(words: Vec<String>) -> HashMap<usize, Vec<String>> {
    let mut groups: HashMap<usize, Vec<String>> = HashMap::new();
    for word in words {
        let length = word.len();
        groups.entry(length).or_default().push(word);
    }
    groups
}

fn main() {
    let words = vec![
        String::from("cat"),
        String::from("horse"),
        String::from("dog"),
        String::from("mouse"),
    ];
    let groups = group_by_length(words);

    if let Some(short) = groups.get(&3) {
        println!("Three letters: {:?}", short);
    }
    println!("{} groups", groups.len());
}
