fn main() {
    let mut o = Some(String::from("a"));
    let r = o.as_mut().unwrap();
    r.push('!');
    let s = o.take().unwrap();
    println!("{}", s);
}
