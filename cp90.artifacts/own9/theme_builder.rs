#[derive(Debug, Clone, Default)]
struct Theme {
    name: String,
    colors: Vec<String>,
    dark: bool,
}

struct ThemeBuilder {
    theme: Theme,
}

impl ThemeBuilder {
    fn new(name: &str) -> Self {
        ThemeBuilder { theme: Theme { name: name.to_owned(), ..Default::default() } }
    }
    fn color(mut self, color: &str) -> Self {
        self.theme.colors.push(color.to_owned());
        self
    }
    fn dark(mut self, dark: bool) -> Self {
        self.theme.dark = dark;
        self
    }
    fn build(self) -> Theme {
        self.theme
    }
}

fn describe(theme: &Theme) -> String {
    let kind = if theme.dark { "dark" } else { "light" };
    format!("{} is {} with {}", theme.name, kind, theme.colors.join(", "))
}

fn main() {
    let theme = ThemeBuilder::new("Night").color("navy").color("gray").dark(true).build();
    println!("{}", describe(&theme));
    let mut day = Theme { dark: false, ..theme.clone() };
    day.name = "Day".to_string();
    let themes = [theme, day];
    let names: Vec<&String> = themes.iter().map(|t| &t.name).collect();
    println!("{names:?}");
}
