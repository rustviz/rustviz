fn main() {
    let mut a = String::from("a");
    let mut b = String::from("b");
    let mut r = &mut a;
    r.push('1');
    if r.len() > 1 {
        r = &mut b;
    }
    println!("switched");
    r.push('2');
    println!("{a} {b}");
}
