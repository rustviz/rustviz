fn send_to(message: String, nickname: Option<&str>) {
    if let Some(name) = nickname {
        println!("{name}: {message}");
    } else {
        println!("everyone: {message}");
    }
    let length = message.len();
    println!("{length} letters sent");
}
