// fx3: a loan end inside the right side of a `||` chain. The right side of
// `c || { .. }` runs only where `c` is false; r's last use is there.
fn or_chain(c: bool, d: bool) {
    let mut s = String::from("s");
    let r = &s;
    if c || { println!("{}", r); d } {
        println!("yes");
    }
    s.clear();
}
