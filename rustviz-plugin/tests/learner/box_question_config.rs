struct Config {
    port: Box<u16>,
    host: String,
}

fn load(port: &str, host: Option<String>) -> Result<Config, Box<dyn std::error::Error>> {
    let port = Box::new(port.parse()?);
    let host = host.ok_or("no host")?;
    Ok(Config { port, host })
}

fn main() {
    match load("80", Some(String::from("local"))) {
        Ok(config) => println!("{}:{}", config.host, config.port),
        Err(error) => println!("{}", error),
    }
}
