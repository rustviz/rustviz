fn split_pair(line: &str) -> Option<(&str, &str)> {
    let colon = line.find(':')?;
    let key = &line[..colon];
    let value = &line[colon + 1..];
    Some((key, value.trim()))
}

fn main() {
    let header = String::from("Host: example.org");

    match split_pair(&header) {
        Some((key, value)) => println!("{} is {}", key, value),
        None => println!("Not a header: {}", header),
    }

    let bytes = header.into_bytes();
    println!("{} bytes", bytes.len());
}
