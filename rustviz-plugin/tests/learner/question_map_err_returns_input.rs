fn read_port(text: String) -> Result<u16, String> {
    let port: u16 = text.parse().map_err(|_| format!("{text} is not a port"))?;
    if port < 1024 {
        return Err(text);
    }
    println!("using {text}");
    Ok(port)
}
fn main() {
    println!("{:?}", read_port(String::from("8080")));
    println!("{:?}", read_port(String::from("web")));
}
