// fubatch1 item 1 (red team rt37, F8): `*r2 = &mut b` with `r2 = &mut r1`
// gives r1 the reference to b (runtime: r1 prints "beta!"). The borrow
// checker keeps a borrowed until r1's last use, by r1's lifetime alone.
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
