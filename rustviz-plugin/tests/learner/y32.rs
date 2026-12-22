fn main() {
    let mut s = String::from("abc");
    let mut n = 0;
    let r = loop {
        n += 1;
        if n > 3 {
            break None;
        }
        if s.len() > 2 {
            break Some(s.as_mut_str());
        }
    };
    println!("{n}");
    if let Some(p) = r {
        p.make_ascii_uppercase();
    }
    println!("{s}");
}
