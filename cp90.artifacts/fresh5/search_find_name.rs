fn find_position(names: &Vec<String>, wanted: &str) -> Option<usize> {
    for (i, name) in names.iter().enumerate() {
        if name == wanted {
            return Some(i);
        }
    }
    None
}

fn main() {
    let mut names = vec![String::from("Zoe"), String::from("Adam"), String::from("Mia")];
    names.sort();
    let wanted = "Mia";
    if let Some(position) = find_position(&names, wanted) {
        let name = &names[position];
        println!("{} is at position {}", name, position);
    } else {
        names.push(wanted.to_string());
    }
    let last = names.last();
    println!("Last name: {:?}", last);
}
