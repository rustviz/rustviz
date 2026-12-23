fn column_sums(table: &Vec<Vec<i32>>) -> Vec<i32> {
    let mut sums = vec![0; table[0].len()];
    for row in table {
        for (i, value) in row.iter().enumerate() {
            sums[i] += value;
        }
    }
    sums
}

fn main() {
    let text = "3 1 4\n1 5 9\n2 6 5";
    let mut table = Vec::new();
    for line in text.lines() {
        let row: Vec<i32> = line
            .split_whitespace()
            .map(|word| word.parse().expect("not a number"))
            .collect();
        table.push(row);
    }

    let sums = column_sums(&table);
    println!("Table: {:?}", table);
    println!("Column sums: {:?}", sums);
}
