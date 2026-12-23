fn store(name: String, list: &mut Vec<String>) -> Option<String> {
    if name.is_empty() {
        println!("no name");
        return None;
    }
    if list.contains(&name) {
        return Some(name);
    }
    list.push(name);
    None
}
