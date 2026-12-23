fn add_guest(guests: &mut Vec<String>, name: &str, limit: usize) {
    let list = &mut *guests;
    if list.len() < limit {
        list.push(name.to_string());
        return;
    }
    guests.clear();
}
