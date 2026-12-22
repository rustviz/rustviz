struct Board {
    points: [u32; 3],
    pair: (u64, u64),
}
fn main() {
    let board = Board { points: [3, 5, 0], pair: (0, 1) };
    println!("{} {}", board.points[1], board.pair.0);
}
