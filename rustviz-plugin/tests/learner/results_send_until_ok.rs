fn send(message: String) -> Result<usize, String> {
    if message.len() > 12 {
        return Err(message);
    }
    println!("sent: {message}");
    Ok(message.len())
}

fn main() {
    let mut message = String::from("see you at the station");
    let mut tries = 0;
    while let Err(back) = send(message) {
        tries += 1;
        message = back;
        message.truncate(20 - 5 * tries);
    }
    println!("{tries} tries");
}
