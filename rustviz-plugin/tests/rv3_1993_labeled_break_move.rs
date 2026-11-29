fn main() {
    let mut s = String::from("x");
    let mut o: Option<String> = None;
    let c = move || s.len();
    'blk: {
        if true { break 'blk; }
        s = String::from("x");
        return;
    }
    o = None;
}
