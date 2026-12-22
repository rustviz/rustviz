use std::sync::RwLock;

fn main() {
    let settings = RwLock::new(String::from("dark"));
    let is_dark = {
        let theme = settings.read().unwrap();
        theme.as_str() == "dark"
    };
    if is_dark {
        let mut theme = settings.write().unwrap();
        theme.clear();
        theme.push_str("light");
    }
    println!("{}", settings.read().unwrap());
}
