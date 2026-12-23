struct Matrix {
    data: Vec<Vec<f64>>,
    rows: usize,
    cols: usize,
}

impl Matrix {
    fn new(rows: usize, cols: usize) -> Matrix {
        let data = vec![vec![0.0; cols]; rows];
        Matrix { data, rows, cols }
    }

    fn set(&mut self, row: usize, col: usize, value: f64) {
        self.data[row][col] = value;
    }

    fn get(&self, row: usize, col: usize) -> Option<&f64> {
        self.data.get(row)?.get(col)
    }
}

fn main() {
    let mut matrix = Matrix::new(2, 3);
    matrix.set(1, 2, 7.5);
    println!("{} x {}", matrix.rows, matrix.cols);
    match matrix.get(1, 2) {
        Some(value) => println!("Value: {}", value),
        None => println!("Outside of the matrix"),
    }
    println!("{:?}", matrix.get(5, 0));
}
