fn first_long(v: &[String]) -> Option<&String> {
    for s in v {
        if s.len() > 3 {
            return Some(s);
        }
    }
    None
}
fn main() {
    let mut v = vec![String::from("ab"), String::from("abcd")];
    let r = first_long(&v);
    println!("{:?}", r);
    v.push(String::from("z"));
}
