fn first<'a>(s: &'a String) -> &'a str {
    s.as_str()
}

fn split(s: String) -> (String, i32) {
    (s, 1)
}

fn main() {
    let s = String::from("hey");
    let mut s2 = String::from("hi");
    let mut b = Box::new(s2);
    let s = &s;
    let mut n = 0;
    let mut r2 = s;
    let m = b.as_mut();
    (s2, n) = split(String::from("rust"));
    if s.is_empty() {
        let r3 = &s2;
        let x2 = first(&s2);
    } else if m.len() > 2 {
        println!("{}", s);
        println!("{} {}", n, r2);
    }
}
