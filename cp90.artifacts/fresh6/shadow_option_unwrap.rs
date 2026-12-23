struct Config {
    name: Option<String>,
    size: Option<u32>,
}

fn show(config: Config) {
    let name = match config.name {
        Some(name) => name,
        None => String::from("unnamed"),
    };
    let size = if let Some(size) = config.size {
        size
    } else {
        println!("Using the default size");
        10
    };
    println!("{} has size {}", name, size);
}

fn main() {
    let name = Some(String::from("window"));
    let config = Config { name, size: None };
    show(config);
    let config = Config { name: None, size: Some(3) };
    show(config);
}
