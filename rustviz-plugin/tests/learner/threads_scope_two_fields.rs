use std::thread;

struct Report {
    title: String,
    lines: Vec<String>,
}

fn main() {
    let mut report = Report { title: String::from("may"), lines: Vec::new() };
    let source = String::from("sales up");
    thread::scope(|s| {
        s.spawn(|| report.title.make_ascii_uppercase());
        s.spawn(|| report.lines.push(source.clone()));
    });
    println!("{}: {:?}", report.title, report.lines);
    let Report { title, .. } = report;
    println!("{title} from {source}");
}
