fn main() {
    let mut slot = Some(String::from("draft"));
    let done = false;
    match slot {
        Some(ref mut text) if !done => {
            text.push_str(" v2");
            println!("{text}");
        }
        Some(_) => println!("done"),
        None => slot = Some(String::from("new")),
    }
    println!("{slot:?}");
}
