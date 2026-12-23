fn transpose(matrix: &Vec<Vec<i32>>) -> Vec<Vec<i32>> {
    let rows = matrix.len();
    let cols = matrix[0].len();
    let mut result = vec![vec![0; rows]; cols];
    for i in 0..rows {
        for j in 0..cols {
            result[j][i] = matrix[i][j];
        }
    }
    result
}

fn main() {
    let matrix = vec![vec![1, 2, 3], vec![4, 5, 6]];
    let flipped = transpose(&matrix);
    for row in &flipped {
        println!("{:?}", row);
    }
    println!("{} rows became {} columns", matrix.len(), flipped[0].len());
}
