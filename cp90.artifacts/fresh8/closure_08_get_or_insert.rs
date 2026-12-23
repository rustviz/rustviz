struct Settings {
    theme: Option<String>,
    lookups: u32,
}

impl Settings {
    fn theme(&mut self) -> &String {
        self.lookups += 1;
        self.theme.get_or_insert_with(|| {
            println!("loading the theme");
            String::from("dark")
        })
    }
}

fn main() {
    let mut settings = Settings {
        theme: None,
        lookups: 0,
    };
    let theme = settings.theme();
    println!("theme: {}", theme);

    let length = settings.theme().len();
    println!("{} letters", length);
    println!("{} lookups", settings.lookups);
}
