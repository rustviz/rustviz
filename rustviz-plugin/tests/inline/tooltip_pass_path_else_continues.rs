fn take(v: &mut Vec<String>, keep: bool) {
    while let Some(s) = v.pop() {
        if keep || s.is_empty() {
            println!("{}", s);
        } else {
            drop(s);
            continue;
        }
        println!("{}", s.len());
    }
}
fn main() {}
