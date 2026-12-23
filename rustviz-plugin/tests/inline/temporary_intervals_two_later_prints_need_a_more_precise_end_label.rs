fn write(a: Option<String>, b: Option<String>, other: String) {
    let r = match &a { Some(x) => x, None => &other };
    println!("{}", r);
    let s = match &b { Some(y) => y, None => &other };
    println!("{}", s);
    println!("{}", s);
}
fn main() {}
