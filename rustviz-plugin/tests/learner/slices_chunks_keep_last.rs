fn main() {
    let codes = vec![7, 7, 1, 2];
    let mut last = None;
    for pair in codes.chunks(2) {
        if pair[0] == pair[1] {
            last = Some(pair);
        }
    }
    println!("{last:?}");
    drop(codes);
}
