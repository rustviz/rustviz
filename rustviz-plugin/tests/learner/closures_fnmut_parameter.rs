fn repeat(times: u32, mut action: impl FnMut(u32)) {
    for i in 0..times {
        action(i);
    }
}

fn main() {
    let mut squares = Vec::new();
    let mut total = 0;
    repeat(4, |i| {
        let square = i * i;
        squares.push(square);
        total += square;
    });
    println!("{total}");
    squares.pop();
    println!("{:?}", squares);
}
