fn answer(message: String, choice: u32) {
    match choice {
        0 => drop(message),
        1 => println!("{message}"),
        _ => {
            let copy = message.clone();
            println!("{copy} and {message}");
        }
    }
    println!("answered {choice}");
}
