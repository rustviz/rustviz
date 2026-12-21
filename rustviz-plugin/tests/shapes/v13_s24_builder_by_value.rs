// shape: fields: a by-value builder chain.
// Found by ver13 (probes/shapes/s24_builder_by_value.rs).
struct Req {
    url: String,
    body: Option<String>,
}

impl Req {
    fn new(url: &str) -> Req {
        Req { url: url.to_string(), body: None }
    }
    fn body(mut self, b: String) -> Req {
        self.body = Some(b);
        self
    }
}

fn main() {
    let payload = String::from("{}");
    let r = Req::new("http://x").body(payload);
    println!("{} {:?}", r.url, r.body);
}
