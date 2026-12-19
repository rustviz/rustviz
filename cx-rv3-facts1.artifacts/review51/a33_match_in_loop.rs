fn main() {
    let mut out = Vec::new();
    for n in 0..8 {
        let s = n.to_string();
        match n {
            3 => out.push(s),
            6 => break,
            _ => println!("{}", s),
        }
    }
    println!("{}", out.len());
}
