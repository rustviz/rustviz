fn clear(basket: Box<(String, i32)>, yes: bool) {
    match *basket {
        (text, 0) => drop(text),
        all if yes => drop(all),
        _ => {}
    }
}
