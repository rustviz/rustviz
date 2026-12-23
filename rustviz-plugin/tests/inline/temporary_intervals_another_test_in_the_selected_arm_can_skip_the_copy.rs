fn write(text: Option<String>, other: String, decide: bool) {
    let r = match &text {
        Some(x) => if decide { x } else { &other },
        None => &other,
    };
    println!("{}", r);
    let last = match &text { Some(y) => y, None => &other };
    println!("{}", last);
}
fn main() {}
