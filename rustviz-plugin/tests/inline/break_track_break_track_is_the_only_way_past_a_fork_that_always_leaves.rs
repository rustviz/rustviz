fn all_leave(first: bool) {
    let value = String::from("v");
    loop {
        if first {
            println!("{}", value);
            break;
        } else {
            println!("no {}", value);
            break;
        }
    }
    println!("{}", value);
}
