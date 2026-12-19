struct Parcel(String);
fn main() {
    let mut contents = Vec::new();
    let mut push = |s| contents.insert(0, Parcel(s));
    push(String::from("one"));
    push(String::from("two"));
}
