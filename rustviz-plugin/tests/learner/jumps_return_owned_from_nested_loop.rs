fn find_pair(names: Vec<String>, size: usize) -> Option<(String, usize)> {
    for (index, name) in names.into_iter().enumerate() {
        for letter in name.chars() {
            if letter == '-' {
                return None;
            }
        }
        if name.len() == size {
            return Some((name, index));
        }
    }
    None
}

fn main() {
    let names = vec![String::from("Jo"), String::from("Mary"), String::from("Al-X")];
    if let Some((name, index)) = find_pair(names, 4) {
        println!("{name} at {index}");
    }
}
