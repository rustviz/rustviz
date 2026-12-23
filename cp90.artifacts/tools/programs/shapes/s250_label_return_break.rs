fn first_match(groups: Vec<Vec<String>>, wanted: &str) -> Option<String> {
    'groups: for group in groups {
        for name in group {
            if name == wanted {
                return Some(name);
            }
            if name.is_empty() {
                continue 'groups;
            }
            println!("not {name}");
        }
    }
    None
}
