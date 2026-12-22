use std::collections::HashSet;

fn main() {
    let mut seen = HashSet::new();
    let mut unique = Vec::new();
    for name in vec![String::from("Ann"), String::from("Ann")] {
        if !seen.insert(name.clone()) {
            println!("{name} again");
            continue;
        }
        unique.push(name);
    }
    println!("{unique:?}");
}
