type Grid = Vec<Vec<i32>>;

fn add(a: &Grid, b: &Grid) -> Result<Grid, String> {
    if a.len() != b.len() {
        return Err(String::from("Different number of rows"));
    }
    let mut sum = Vec::new();
    for i in 0..a.len() {
        let mut row = Vec::new();
        for j in 0..a[i].len() {
            row.push(a[i][j] + b[i][j]);
        }
        sum.push(row);
    }
    Ok(sum)
}

fn main() {
    let a = vec![vec![1, 2], vec![3, 4]];
    let b = vec![vec![10, 20], vec![30, 40]];
    match add(&a, &b) {
        Ok(sum) => println!("{:?} + {:?} = {:?}", a, b, sum),
        Err(e) => println!("Cannot add: {}", e),
    }
}
