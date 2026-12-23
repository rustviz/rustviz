fn parse_port(text: String) -> Result<u16, std::num::ParseIntError> {
    let port = text.parse::<u16>()?;
    if port < 1024 {
        return Ok(8080);
    }
    println!("using {text}");
    Ok(port)
}
