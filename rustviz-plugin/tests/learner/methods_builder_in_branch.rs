struct Request {
    url: String,
    body: Option<String>,
}
impl Request {
    fn new(url: &str) -> Self {
        Self { url: url.to_string(), body: None }
    }
    fn body(mut self, text: String) -> Self {
        self.body = Some(text);
        self
    }
}
fn main() {
    let text = String::from("hello");
    let mut req = Request::new("example.com");
    let has_body = text.len() > 3;
    if has_body {
        req = req.body(text);
    }
    println!("{} {:?}", req.url, req.body);
}
