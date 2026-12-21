// CR18: the first arm's label includes its guard, so the two `Some(s)`
// arms are told apart ("Some(s) if s.len() > 3" vs "Some(s)").
fn main() {
    let o = Some(String::from("a"));
    let r = match o {
        Some(s) if s.len() > 3 => s,
        Some(s) => s + "!",
        None => String::new(),
    };
    println!("{}", r);
}
