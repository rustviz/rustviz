fn write(text: Option<String>, other: String) {
    let r = match &text {
        Some(x) => x,
        None => &other,
    };
    println!("{}", r);
    println!("{:?}", text);
}
fn main() {}
