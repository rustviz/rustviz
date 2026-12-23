struct Config {
    host: String,
    port: Option<u16>,
}

fn address(config: &Config) -> Option<String> {
    let host = &config.host;
    let port = config.port?;
    Some(format!("{host}:{port}"))
}
