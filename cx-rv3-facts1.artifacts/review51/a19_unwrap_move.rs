fn main() {
    let o = Some(String::from("a"));
    let s = o.unwrap();
    let r: Result<String, String> = Ok(String::from("b"));
    let t = r.expect("bad");
    println!("{} {}", s, t);
}
