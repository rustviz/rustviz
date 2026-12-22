#[derive(Debug)]
struct Request {
    url: String,
    headers: Vec<String>,
    body: Option<String>,
}
impl Request {
    fn new(url: &str) -> Self {
        Request { url: url.to_string(), headers: Vec::new(), body: None }
    }
    fn header(mut self, h: &str) -> Self {
        self.headers.push(h.to_string());
        self
    }
    fn body(self, text: String) -> Self {
        Request { body: Some(text), ..self }
    }
}
fn main() {
    let text = String::from("hello");
    let base = Request::new("example.org").header("Accept: text");
    let req = if text.is_empty() {
        base
    } else {
        base.header("Length: 5").body(text)
    };
    println!("{} {:?} {:?}", req.url, req.headers, req.body);
}
