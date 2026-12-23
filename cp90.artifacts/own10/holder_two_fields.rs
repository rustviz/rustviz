struct Report<'a> {
    title: &'a str,
    lines: Vec<&'a str>,
}

impl<'a> Report<'a> {
    fn add_line(&mut self, line: &'a str) {
        self.lines.push(line);
    }
}

fn main() {
    let title = String::from("Weather");
    let morning = String::from("rain");
    let evening = String::from("sun");
    let mut report = Report { title: &title, lines: Vec::new() };
    report.add_line(&morning);
    report.add_line(&evening);
    println!("{}: {}", report.title, report.lines.join(", "));
}
