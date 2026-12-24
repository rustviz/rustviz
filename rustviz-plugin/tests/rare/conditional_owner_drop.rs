// One branch moves the whole String. Both reach the same scope end.
fn finish(arg: String, take: bool) {
    let name = arg;
    if take {
        drop(name);
    }
}
fn replace(target: &mut String) {
    *target = String::from("other");
}
fn main() {}
