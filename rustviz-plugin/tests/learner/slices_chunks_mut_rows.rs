fn main() {
    let mut pixels = vec![9, 9, 9, 9, 9];
    let border = 0;
    for row in pixels.chunks_mut(2) {
        row[0] = border;
        if let [_, last] = row {
            *last += 1;
        } else {
            println!("short row {row:?}");
        }
    }
    pixels.push(border);
    println!("{pixels:?}");
}
