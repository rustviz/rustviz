fn show(n: i32) {
    println!("{n}");
}

fn pick(v: &Vec<i32>, i: usize) -> i32 {
    v[i]
}

fn cell(grid: &Vec<Vec<u8>>, row: usize, col: usize) -> u8 {
    grid[row][col]
}

fn wrap(v: &Vec<i32>) -> Option<i32> {
    Some(v[0])
}

fn early(v: Vec<i32>) -> i32 {
    if v.len() > 3 {
        return v[3];
    }
    0
}

fn main() {
    let v = vec![1, 2, 3];
    show(v[1]);
    let x = v[2];
    let pair = (v[0], x);
    let a = [4, 5, 6];
    show(a[1]);
    println!("{} {}", pair.0, pick(&v, 0));
}
