fn main() {
    let mut data = vec![0];
    for _ in 0..2 {
        data.push(
            data.len()
        );
    }
    assert_eq!(data, [0, 1, 2]);
}
