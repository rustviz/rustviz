fn main() {
    for i in 0..3 {
        let t = String::new();
        if i == 1 { continue; }
        drop(t);
    }
    for j in 0..3 {
        let s = String::new();
        if j == 1 { break; }
        drop(s);
    }
}
