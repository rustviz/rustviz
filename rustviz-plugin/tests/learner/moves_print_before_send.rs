// Fixed error[E0382]: borrow of moved value: `message`
fn send(message: String) -> Result<usize, String> {
    if message.is_empty() {
        return Err(message);
    }
    Ok(message.len())
}

fn main() {
    let message = String::from("see you at eight");
    println!("sending: {message}");
    match send(message) {
        Ok(bytes) => println!("{bytes} bytes sent"),
        Err(unsent) => println!("not sent: {unsent}"),
    }
}
