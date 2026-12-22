fn main() {
    let mut s = String::from("abc");
    let mut tries = 0;
    let r = loop {
        tries += 1;
        s.push('x');
        if s.len() > 5 {
            break s.as_mut_str();
        }
    };
    println!("{tries}");
    r.make_ascii_uppercase();
    println!("{s}");
}
