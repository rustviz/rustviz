fn send(message: String, attempt: u32) -> Result<(), String> {
    if attempt < 2 { Err(message) } else { Ok(()) }
}
fn main() {
    let mut message = String::from("hello");
    let mut attempt = 0;
    loop {
        match send(message, attempt) {
            Ok(()) => break,
            Err(returned) => {
                println!("retrying {returned}");
                message = returned;
            }
        }
        attempt += 1;
    }
    println!("sent after {attempt} retries");
}
