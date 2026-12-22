struct Config {
    host: String,
    port: u16,
    tags: Vec<String>,
}
fn main() {
    let config = Config {
        host: String::from("localhost"),
        port: 80,
        tags: vec![String::from("dev")],
    };
    let Config { host, port, mut tags } = config;
    if port == 80 {
        tags.push(String::from("web"));
    }
    let url = host + ":80";
    println!("{url} {tags:?}");
}
