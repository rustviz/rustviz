fn main() {
    let digits = vec![1, 1, 2, 3, 3];
    let mut iter = digits.iter().peekable();
    let mut runs = Vec::new();
    while let Some(digit) = iter.next() {
        let mut length = 1;
        while iter.peek() == Some(&digit) {
            iter.next();
            length += 1;
        }
        runs.push((digit, length));
    }
    println!("{:?}", runs);
    drop(digits);
}
