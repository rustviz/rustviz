fn main() {
    let mut a = String::from("hi");
    let mut b = String::from("you");
    let c = a.len() > 1;
    let r;
    if c {
        r = &a;
    } else {
        r = &b;
    }
    println!("{r}");
    a.push('!');
    b.push('!');
}
