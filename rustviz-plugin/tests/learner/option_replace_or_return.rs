fn main() {
    let mut holder = None;
    let first = holder.replace(String::from("one"));
    if first.is_some() {
        println!("was full");
        return;
    }
    let second = holder.replace(String::from("two"));
    println!("{second:?} {holder:?}");
}
