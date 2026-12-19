fn main() {
    let mut s = String::from("a");
    s.push('b'); s.push('c');
    let r = &s; let q = &s;
    println!("{} {}", r, q);
}
