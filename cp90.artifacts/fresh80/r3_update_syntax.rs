struct Settings {
    font: String,
    language: String,
    size: u32,
}

fn main() {
    let defaults = Settings {
        font: String::from("Serif"),
        language: String::from("en"),
        size: 12,
    };

    let mine = Settings {
        font: String::from("Mono"),
        ..defaults
    };

    println!("{} {} {}", mine.font, mine.language, mine.size);
    println!("Default font: {} at {}", defaults.font, defaults.size);
}
