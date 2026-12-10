fn main() {
    let mut s = String::from("a");
    let mut t = String::from("b");
    let y = Some(1);
    let mut r = &mut t;
    let q = &mut s;
    if let Some(_n) = y && { r = q; r.len() > 3 } {
        r.push('!');
    }
    println!("{}", t);
}
