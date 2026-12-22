fn main() {
    let mut name = String::from("ann");
    let shout = name.len() > 2;
    let mut part = None;
    if shout { part = Some(name.as_mut_str()); }
    println!("checking");
    println!("still checking");
    if let Some(p) = part { p.make_ascii_uppercase(); }
    println!("{}", name);
}
