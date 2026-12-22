use std::collections::BTreeMap;

fn main() {
    let words = vec!["bee", "ant", "", "bat"];
    let mut groups: BTreeMap<char, Vec<&str>> = BTreeMap::new();
    for word in &words {
        let Some(first) = word.chars().next() else {
            continue;
        };
        groups.entry(first).or_default().push(word);
    }
    for (letter, group) in &groups {
        println!("{letter}: {}", group.join(" "));
    }
    drop(words);
    if let Some(group) = groups.get_mut(&'a') {
        group.clear();
    }
    println!("{groups:?}");
}
