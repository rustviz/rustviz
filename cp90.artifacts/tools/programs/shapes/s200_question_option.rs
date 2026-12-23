fn middle(first: Option<String>, last: Option<String>) -> Option<String> {
    let mut name = first?;
    println!("first: {name}");
    name.push(' ');
    let end = last?;
    name.push_str(&end);
    println!("full: {name}");
    Some(name)
}
