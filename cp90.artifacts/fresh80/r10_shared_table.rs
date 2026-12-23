fn find_index(names: &[String], wanted: &str) -> Option<usize> {
    for (index, name) in names.iter().enumerate() {
        if name == wanted {
            return Some(index);
        }
    }
    None
}

fn seat_distance(names: &[String], a: &str, b: &str) -> Option<usize> {
    let first = find_index(names, a)?;
    let second = find_index(names, b)?;
    Some(first.abs_diff(second))
}

fn main() {
    let names = vec![
        String::from("Ana"),
        String::from("Bram"),
        String::from("Chidi"),
    ];
    match seat_distance(&names, "Ana", "Chidi") {
        Some(distance) => println!("{} seats apart", distance),
        None => println!("Not both among {} guests", names.len()),
    }
}
