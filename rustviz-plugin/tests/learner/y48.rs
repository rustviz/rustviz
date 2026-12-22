fn main() {
    let mut a = String::from("a");
    let b = String::from("b");
    let first = a.len() > b.len();
    let r = if first { a.as_str() } else { b.as_str() };
    println!("{r}");
    a.push('c');
    println!("{a} {b}");
}
