fn long(items: Vec<Option<String>>) -> Vec<String> {
    let mut out = Vec::new();
    for item in items {
        let s = match item {
            Some(s) if s.len() < 3 => continue,
            Some(s) => s,
            None => continue,
        };
        out.push(s);
    }
    out
}
fn main() {
    println!("{:?}", long(vec![Some(String::from("abcd")), None]));
}
