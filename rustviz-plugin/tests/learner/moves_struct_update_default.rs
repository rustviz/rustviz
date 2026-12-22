#[derive(Clone, Debug)]
struct Config {
    host: String,
    port: u16,
    tags: Vec<String>,
}
impl Default for Config {
    fn default() -> Self {
        Config { host: String::from("localhost"), port: 80, tags: vec![] }
    }
}
fn main() {
    let base = Config { port: 8080, ..Default::default() };
    let test = Config { host: String::from("test"), ..base.clone() };
    let live = Config { host: String::from("live"), port: 443, ..base };
    println!("{} {}", base.host, base.port);
    println!("{test:?} {live:?}");
}
