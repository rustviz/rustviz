fn register(name: String, age: &str, list: &mut Vec<String>) -> Option<usize> {
    let first = name.chars().next()?;
    if first.is_numeric() {
        return None;
    }
    let years: u32 = age.parse().ok()?;
    println!("{name}, {years}");
    list.push(name);
    Some(list.len())
}
