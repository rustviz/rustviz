fn write(text: Option<String>, other: String) {
    let mut r = &other;
    println!("{}", r);
    r = match &text { Some(x) => x, None => &other };
    println!("{}", r);
}
fn read(item: Option<String>, alt: String) {
    let r = match &item { Some(y) => y, None => &alt };
    println!("{}", r);
}
fn main() {}
