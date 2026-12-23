fn main() {
    let mut v = Vec::new();
    let s = String::from("s");
    v.insert(0, format!("{s}"));
    let x = String::from("a");
    v.insert(line!() as usize - line!() as usize, x);
    let mut w = Vec::new();
    w.insert(0, vec![String::from("b")]);
}
