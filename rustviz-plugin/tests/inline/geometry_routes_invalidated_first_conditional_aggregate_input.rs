fn read(_: &String) {}
fn conditional(flag: bool) {
    let mut a = String::from("a");
    let mut b = String::from("b");
    let mut c = String::from("c");
    let items = [if flag { &a } else { &b }, &c];
    let second = items[1];
    read(second);
    a.clear();
    b.clear();
    c.clear();
}
