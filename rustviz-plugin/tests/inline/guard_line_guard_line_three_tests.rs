fn grade(work: Option<String>) -> String {
    match work {
        Some(w) if w.len() > 9 => w,
        Some(w) if w.is_empty() => String::from("empty"),
        Some(w) if w.starts_with('x') => w + "!",
        Some(w) => format!("({w})"),
        None => String::from("none"),
    }
}
fn main() { println!("{}", grade(Some(String::from("xyz")))); }
