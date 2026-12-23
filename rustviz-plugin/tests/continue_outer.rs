fn main() {
    let rows = vec![vec![3, 8], vec![5, -1]];
    'outer: for row in &rows {
        for &n in row {
            if n < 0 {
                continue 'outer;
            }
            println!("{:?}", row);
        }
        println!("done");
    }
    for row in &rows {
        if row.len() > 3 {
            println!("{:?}", row);
        } else {
            println!("short");
        }
        println!("next");
    }
}
