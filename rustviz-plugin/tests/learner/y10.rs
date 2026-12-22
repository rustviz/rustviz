fn main() {
    let mut name = String::from("ann");
    let mut other = String::from("bob");
    let first = name.len() > other.len();
    let part = if first {
        name.as_mut_str()
    } else {
        other.as_mut_str()
    };
    println!("chosen");
    part.make_ascii_uppercase();
    println!("{name} {other}");
}
