// Only the left arm invalidates the loan. Reading the old iterator
// after the join would keep it alive on that arm, too.
fn revisit(mut left: Vec<String>, right: Vec<String>, choose: bool) {
    let mut it = left.iter();
    let first = it.next();
    if choose {
        left.push(String::new());
    } else {
        println!("{first:?} {it:?}");
    }
    it = right.iter();
    println!("{it:?}");
}
fn main() {}
