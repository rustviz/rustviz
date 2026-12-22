fn main() {
    let rows = vec![vec!["ash", "elm"], vec!["oak", "fir"]];
    let mut steps = 0;
    let found = 'search: loop {
        for row in &rows {
            for tree in row {
                steps += 1;
                if tree.starts_with('o') {
                    break 'search tree.to_string();
                }
            }
        }
        break String::from("none");
    };
    println!("{found} after {steps}");
    println!("{} rows", rows.len());
}
