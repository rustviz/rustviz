fn pick(slot: Option<String>, loud: bool) -> String {
    match slot {
        None => String::from("-"),
        Some(s) if loud => s.to_uppercase(),
        Some(s) => s,
    }
}
fn main() { println!("{}", pick(Some(String::from("hi")), false)); }
