struct Holder<'a> {
    r: &'a String,
    n: i32,
}

fn downgrade(s: &mut String) -> &String {
    s
}

fn holder<'a>(s: &'a String) -> Holder<'a> {
    Holder { r: s, n: 0 }
}

fn main() {
    let mut s2 = String::from("ab");
    let mut r = downgrade(&mut s2);
    let h = holder(r);
    println!("{}", r);
    r = &s2;
}

fn same_row() {
    let mut s2 = String::from("ab");
    let mut r = downgrade(&mut s2);
    let h = holder(r);
    println!("{}", r); r = &s2; r = &s2;
}

fn branch_uses(c: bool) {
    let mut s2 = String::from("ab");
    let mut r = downgrade(&mut s2);
    let h = holder(r);
    if c {
        println!("{}", r);
    } else {
        println!("{}", r);
    }
    r = &s2;
}
