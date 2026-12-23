fn initials(first: &str, last: &str) -> Option<String> {
    let mut result = String::new();
    let a = first.chars().next()?;
    result.push(a);
    let b = last.chars().next()?;
    result.push(b);
    Some(result)
}

fn main() {
    let first = String::from("Grace");
    let last = String::from("Moreau");

    if let Some(short) = initials(&first, &last) {
        println!("{} {} signs as {}", first, last, short);
    }
    println!("Without a name: {:?}", initials("", &last));
}
