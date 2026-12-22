#[derive(Debug)]
enum ConfigError {
    Missing(String),
    BadPort(std::num::ParseIntError),
}
impl From<std::num::ParseIntError> for ConfigError {
    fn from(err: std::num::ParseIntError) -> Self {
        ConfigError::BadPort(err)
    }
}

fn port(line: &str) -> Result<u16, ConfigError> {
    let Some((key, value)) = line.split_once('=') else {
        return Err(ConfigError::Missing(line.to_string()));
    };
    let port = value.trim().parse::<u16>()?;
    println!("{key} ok");
    Ok(port)
}

fn main() {
    match port("port = 80") {
        Ok(port) => println!("port {port}"),
        Err(err) => println!("failed: {err:?}"),
    }
}
