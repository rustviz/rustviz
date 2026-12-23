fn find_long(words: &[String], min: usize) -> Option<&String> {
    for w in words {
        if w.len() >= min {
            return Some(w);
        }
    }
    None
}
fn main() {
    let mut v = vec![String::from("hi"), String::from("hello")];
    let found = find_long(&v, 3);
    match found {
        Some(w) => println!("{w}"),
        None => v.push(String::from("none")),
    }
    println!("{}", v.len());
}
