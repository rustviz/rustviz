fn find_index(names: &[String], wanted: &str) -> Option<usize> {
    for i in 0..names.len() {
        if names[i] == wanted {
            return Some(i);
        }
    }
    None
}

fn find_reference<'a>(names: &'a [String], start: char) -> Option<&'a String> {
    for name in names {
        if name.starts_with(start) {
            return Some(name);
        }
    }
    None
}

fn main() {
    let names = vec![String::from("Olga"), String::from("Piet")];
    match find_index(&names, "Piet") {
        Some(index) => println!("Piet is at {}", index),
        None => println!("no Piet"),
    }
    if let Some(name) = find_reference(&names, 'O') {
        println!("{} starts with O", name);
    }
}
