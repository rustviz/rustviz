fn first_low(bytes: &[u8]) -> usize {
    for (i, &item) in bytes.iter().enumerate() {
        if item < 32 {
            return i;
        }
    }
    bytes.len()
}
