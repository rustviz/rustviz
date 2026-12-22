use std::collections::HashMap;

fn main() {
    let mut names = vec![String::from("Ann"), String::from("Bo")];
    let mut places: HashMap<&str, usize> = HashMap::new();
    for (i, name) in names.iter().enumerate() {
        places.insert(name, i);
    }
    let found = places.get("Bo").copied();
    if let Some(place) = found {
        names[place].push_str("bby");
    } else {
        names.push(String::from("Bo"));
    }
    println!("{names:?}");
}
