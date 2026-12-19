fn main() {
    let mut keep: Option<String> = None;
    for n in 0..10 {
        let s = n.to_string();
        if n == 3 {
            keep = Some(s);
        } else if n == 6 {
            if let Some(k) = keep.take() { println!("{}", k); }
        }
    }
}
