fn longest<'a>(a: &'a str, b: &'a str) -> &'a str {
    match a.len() > b.len() {
        true => a,
        false => b,
    }
}
fn main() {
    let mut x = String::from("xx");
    let y = String::from("y");
    let r = longest(&x, &y);
    println!("{r}");
    x.push('z');
    println!("{x}");
}
