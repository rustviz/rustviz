fn main() {
    let mut rows = vec![vec![0, 0], vec![5, 6], vec![7, 8]];
    let source = 2;
    let (above, below) = rows.split_at_mut(source);
    let last = &below[0];
    for row in above.iter_mut() {
        if row[0] != 0 {
            continue;
        }
        row.copy_from_slice(last);
    }
    rows[source].clear();
    println!("{rows:?}");
}
