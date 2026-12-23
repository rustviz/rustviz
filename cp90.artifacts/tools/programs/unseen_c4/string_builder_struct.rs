struct Html {
    text: String,
}

impl Html {
    fn new() -> Self {
        Html { text: String::new() }
    }

    fn heading(mut self, title: &str) -> Self {
        self.text.push_str(&format!("<h1>{}</h1>", title));
        self
    }

    fn paragraph(mut self, body: &str) -> Self {
        self.text.push_str(&format!("<p>{}</p>", body));
        self
    }

    fn build(self) -> String {
        self.text
    }
}

fn main() {
    let html = Html::new();
    let html = html.heading("News").paragraph("Nothing happened today.");
    let page = html.build();
    println!("{}", page);
}
