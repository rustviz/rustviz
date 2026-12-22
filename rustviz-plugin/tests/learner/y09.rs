fn main() {
    let mut name = String::from("ann");
    let shout = name.len() > 2;
    let part = if shout { Some(name.as_mut_str()) } else { None };
    println!("checked");
    if let Some(p) = part {
        p.make_ascii_uppercase();
    }
    println!("{name}");
}
