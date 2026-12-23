fn f(items: &mut Vec<String>) -> Option<String> {
    let first = items.pop()?;
    Some(first)
}
