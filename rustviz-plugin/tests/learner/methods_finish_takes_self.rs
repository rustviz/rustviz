struct Report {
    title: String,
    lines: Vec<String>,
}

impl Report {
    fn new(title: &str) -> Report {
        Report { title: title.to_string(), lines: Vec::new() }
    }

    fn finish(self) -> String {
        let mut text = self.title;
        for line in self.lines {
            text.push('\n');
            text.push_str(&line);
        }
        text
    }
}

fn main() {
    let mut report = Report::new("Sales");
    report.lines.push(String::from("10 pens"));
    report.lines.push(String::from("2 cups"));
    let size = report.lines.len();
    let text = report.finish();
    println!("{text} ({size} lines)");
}
