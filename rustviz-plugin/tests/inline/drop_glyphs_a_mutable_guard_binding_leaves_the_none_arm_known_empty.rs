fn main() {
    let mut slot = Some(String::from("a"));
    if let Some(s) = slot.as_mut() {
        s.push('b');
    }
    match slot {
        Some(_) => println!("full"),
        None => slot = Some(String::from("c")),
    }
    println!("{slot:?}");
}
