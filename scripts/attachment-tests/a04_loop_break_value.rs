fn main() {
    let mut v = vec![String::from("a"), String::from("b")];
    let got = loop {
        if let Some(x) = v.pop() {
            break x;
        }
    };
    v.push(got);
}
