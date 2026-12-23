fn largest_row(table: &Vec<Vec<u32>>) -> &Vec<u32> {
    let mut best = &table[0];
    for row in table {
        let sum: u32 = row.iter().sum();
        let best_sum: u32 = best.iter().sum();
        if sum > best_sum {
            best = row;
        }
    }
    best
}

fn main() {
    let mut table = Vec::new();
    let first = vec![3, 1, 4];
    let second = vec![9, 2, 6];
    table.push(first);
    table.push(second);

    let best = largest_row(&table);
    println!("Best row: {:?}", best);

    for mut row in table {
        row.sort();
        println!("{:?}", row);
    }
}
