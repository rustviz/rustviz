fn load(path: &str) -> Result<String, String> {
    if path.ends_with(".toml") {
        Ok(format!("contents of {}", path))
    } else {
        Err(format!("{} is not a config file", path))
    }
}

fn main() {
    let path = String::from("app.toml");
    let result = load(&path);

    match result {
        Ok(text) => {
            println!("Loaded {} bytes", text.len());
            println!("{}", text);
        }
        Err(message) => eprintln!("Error: {}", message),
    }
    println!("Finished with {}", path);
}
