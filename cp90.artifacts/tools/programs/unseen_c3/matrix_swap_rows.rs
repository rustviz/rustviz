fn print_table(name: &str, table: &[Vec<i32>]) {
    println!("{}:", name);
    for row in table {
        println!("  {:?}", row);
    }
}

fn main() {
    let mut table = vec![vec![1, 1], vec![2, 2], vec![3, 3]];
    print_table("start", &table);

    table.swap(0, 2);
    let last = table.pop();
    if let Some(mut row) = last {
        row.push(0);
        table.insert(0, row);
    }
    print_table("end", &table);

    let first_row = &table[0];
    let length = first_row.len();
    println!("The first row has {} cells", length);
}
