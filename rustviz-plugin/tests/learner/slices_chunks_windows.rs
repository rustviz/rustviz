fn main() {
    let mut data = vec![1, 2, 3, 4, 5];
    for chunk in data.chunks_mut(2) {
        chunk[0] *= 10;
        if chunk.len() < 2 {
            break;
        }
        chunk.swap(0, 1);
    }
    for pair in data.windows(2) {
        println!("{}", pair[1] - pair[0]);
    }
    data.clear();
}
