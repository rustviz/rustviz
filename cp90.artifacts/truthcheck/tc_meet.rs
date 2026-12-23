fn main() {
    let s = String::from("a");
    let r = loop {
        if s.len() > 5 { break &s; }
    };
    println!("{r}");
}
