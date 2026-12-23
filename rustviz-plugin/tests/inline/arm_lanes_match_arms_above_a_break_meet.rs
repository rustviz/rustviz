fn main() {
    let mut v = vec![String::from("a")];
    let tags = [0, 1, 2];
    for t in tags {
        match t {
            0 => v.push(String::from("zero")),
            1 => v.push(String::from("one")),
            _ => break,
        }
    }
    drop(v);
}
