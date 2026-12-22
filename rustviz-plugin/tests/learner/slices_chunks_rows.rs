fn main() {
    let letters = vec!['a', 'b', 'c', 'd', 'e'];
    let mut rows = Vec::new();
    for chunk in letters.chunks(2) {
        if chunk.len() < 2 {
            println!("short row: {chunk:?}");
            break;
        }
        rows.push(chunk);
    }
    let first = rows[0];
    println!("{first:?} of {}", rows.len());
    drop(letters);
}
