// nfix1 (Neon red team F4, p36 as written): `pair[0].len()` passes the
// element `pair[0]` to `len`, not the slice `pair`.
pub fn chunks_and_windows(mut data: Vec<String>) -> usize {
    for chunk in data.chunks_mut(2) {
        if let [a, b] = chunk {
            a.push_str(&b.len().to_string());
        }
    }
    let mut sum = 0;
    for pair in data.windows(2) {
        sum += pair[0].len() + pair[1].len();
    }
    sum
}
