fn value<'a>(config: &'a str, key: &str) -> Option<&'a str> {
    for line in config.lines() {
        let line = line.trim();
        if line.starts_with('#') {
            continue;
        }
        if let Some((name, text)) = line.split_once('=') {
            if name.trim() == key {
                return Some(text.trim());
            }
        }
    }
    None
}

fn main() {
    let config = String::from("# server\nport = 80\nhost = home");
    let host = {
        let key = String::from("host");
        value(&config, &key)
    };
    println!("{host:?} {:?}", value(&config, "user"));
}
