fn main() {
    let mut o = Some(String::from("a"));
    let on = o.is_some();
    let r = if on { o.as_mut() } else { None };
    println!("have it");
    if let Some(s) = r {
        s.push('b');
    }
    println!("{:?}", o);
}
