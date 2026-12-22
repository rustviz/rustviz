fn main() {
    let mut o = Some(String::from("a"));
    let r = o.as_mut();
    println!("have it");
    if let Some(s) = r {
        s.push('b');
    }
    println!("{:?}", o);
}
