fn replace_last(names: &mut Vec<String>, name: Option<String>) -> Option<usize> {
    match name {
        Some(new) => {
            let last = names.last_mut()?;
            *last = new;
        }
        None => {
            names.pop();
        }
    }
    Some(names.len())
}
