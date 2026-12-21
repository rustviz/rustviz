// fubatch4 (item 1's class, a sibling): in a loop, `n > 1 && { r = &s; n > 5 }`
// assigns r before the test turns out true, so the `if` body is entered only
// with r = &s. Before the condition r can refer to s or t (an earlier pass
// may have assigned it); the slant into the body must not say that too.
fn main() {
    let s = String::from("s");
    let t = String::from("t");
    let mut r = &t;
    for n in 0..3 {
        if n > 1 && { r = &s; n > 5 } {
            println!("{}", r);
        }
        println!("{}", r);
    }
}
