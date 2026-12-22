use std::collections::HashMap;

fn main() {
    let names = vec![String::from("Ann"), String::from("Bob"), String::from("Al")];
    let mut groups: HashMap<char, Vec<String>> = HashMap::new();
    for name in names {
        let first = name.chars().next().unwrap_or('?');
        let group = groups.entry(first).or_default();
        group.push(name);
    }
    for (letter, group) in &groups {
        println!("{letter}: {}", group.len());
    }
    let a_names = groups.remove(&'A');
    println!("{:?}", a_names);
}
