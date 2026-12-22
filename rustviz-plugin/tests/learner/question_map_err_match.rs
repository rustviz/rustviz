fn port(text: &str) -> Result<u16, String> {
    text.parse::<u16>().map_err(|e| e.to_string())
}

fn main() {
    let text = String::from("80a");
    match port(&text) {
        Ok(n) => println!("port {n}"),
        Err(message) => {
            println!("{text}: {message}");
            return;
        }
    }
    println!("ready");
}
