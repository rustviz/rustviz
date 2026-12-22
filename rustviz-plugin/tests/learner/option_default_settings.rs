#[derive(Default, Debug)]
struct Settings {
    name: String,
    volume: u8,
    theme: Option<String>,
}
fn load(saved: Option<Settings>) -> Settings {
    let mut settings = saved.unwrap_or_default();
    if settings.name.is_empty() {
        settings.name = String::from("guest");
        return settings;
    }
    let theme = settings.theme.get_or_insert_with(|| String::from("dark"));
    theme.push_str("-v2");
    settings
}
fn main() {
    let guest = load(None);
    let saved = Settings { name: String::from("Kim"), volume: 7, ..Default::default() };
    let kim = load(Some(saved));
    println!("{guest:?} {} {:?}", kim.volume, kim.theme);
}
