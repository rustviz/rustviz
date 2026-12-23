fn main() {
    let mut v = vec![String::from("a")];
    let tags = [0, 1, 2];
    for t in tags {
        if t == 0 {
            v.push(String::from("zero"));
        } else {
            v.clear();
            break;
        }
    }
    drop(v);
}
