fn register(s: String) -> Option<String> { Some(s) }

fn welcome(s: String, more: String) {
    match register(s) {
        None => print!("{more}"),
        _ => println!("Ready"),
    }
}

fn waiting(s: String, message: String) {
    if let None = register(s) {
        println!("{message}")
    } else {
        print!("Next")
    }
}

fn watch(note: String) {
    match note {
        _ => println!("{note}"),
    }
    let saved = note;
}
