fn main() {
    let line = String::from("  7 apples ");
    let line = line.trim();
    let mut parts = line.split(' ');
    let total = loop {
        let Some(part) = parts.next() else {
            break 0;
        };
        let part = match part.parse::<u32>() {
            Ok(number) => number,
            Err(_) => continue,
        };
        break part + 1;
    };
    println!("{total} from {line}");
}
