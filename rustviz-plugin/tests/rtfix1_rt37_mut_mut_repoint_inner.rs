fn main() {
    let mut a = String::from("alpha");
    let mut b = String::from("beta");
    let mut r1 = &mut a;
    let r2: &mut &mut String = &mut r1;
    *r2 = &mut b;
    r2.push_str("!");
    println!("{}", r1);
    println!("{} {}", a, b);
}
