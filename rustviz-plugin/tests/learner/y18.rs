fn main() {
    let mut s = String::from("a");
    let keep = s.len() == 1;
    let slot = if keep { Some(&mut s) } else { None };
    println!("waiting");
    match slot {
        Some(r) => r.push('b'),
        None => println!("none"),
    }
    println!("{s}");
}
