struct Report {
    title: String,
    lines: Vec<String>,
}

impl Report {
    fn line(&mut self, text: &str) -> &mut Self {
        self.lines.push(text.to_string());
        self
    }

    fn finish(self) -> String {
        format!("{}\n{}", self.title, self.lines.join("\n"))
    }
}

fn main() {
    let mut report = Report {
        title: String::from("Week 12"),
        lines: Vec::new(),
    };

    report.line("Sales went up").line("Returns went down");
    println!("{} lines so far", report.lines.len());

    let text = report.finish();
    println!("{}", text);
}
