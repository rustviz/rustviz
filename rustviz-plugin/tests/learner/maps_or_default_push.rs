use std::collections::HashMap;

fn main() {
    let mut teams: HashMap<char, Vec<String>> = HashMap::new();
    for name in ["Ann", "Al", "Bo"] {
        let Some(letter) = name.chars().next() else {
            continue;
        };
        teams.entry(letter).or_default().push(String::from(name));
    }
    println!("{}", teams.len());
}
