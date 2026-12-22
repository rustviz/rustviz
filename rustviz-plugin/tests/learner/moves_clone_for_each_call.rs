// Fixed error[E0382]: borrow of moved value: `settings`
#[derive(Clone)]
struct Settings {
    theme: String,
    size: u32,
}

fn open_window(id: u32, settings: Settings) -> u32 {
    if settings.size == 0 {
        return 0;
    }
    println!("window {id}: {}", settings.theme);
    settings.size * id
}

fn main() {
    let settings = Settings { theme: String::from("dark"), size: 12 };
    let mut area = 0;
    for id in 1..=3 {
        area += open_window(id, settings.clone());
    }
    println!("{area} in {}", settings.theme);
}
