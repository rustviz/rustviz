fn main() {
    let mut digits = vec![7, 0, 0];
    let mut removed = 0;
    while digits.len() > 1 && digits.ends_with(&[0]) {
        digits.pop();
        removed += 1;
    }
    println!("{digits:?} {removed}");
}
