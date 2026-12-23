fn find_index(names: Vec<String>, wanted: String) -> Option<usize> {
    for (index, name) in names.iter().enumerate() {
        if *name == wanted {
            return Some(index);
        }
    }
    println!("{wanted} not found");
    None
}
