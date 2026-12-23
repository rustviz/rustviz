fn edit(mut slot: Option<String>, done: bool) {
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
