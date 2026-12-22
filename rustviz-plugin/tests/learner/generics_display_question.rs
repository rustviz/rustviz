use std::fmt;
struct Matrix {
    rows: [[i32; 2]; 2],
}
impl fmt::Display for Matrix {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        for row in &self.rows {
            let [a, b] = row;
            writeln!(f, "{a} {b}")?;
        }
        Ok(())
    }
}
fn main() {
    let mut m = Matrix { rows: [[1, 2], [3, 4]] };
    let row = &mut m.rows[1];
    row[0] = 7;
    row.swap(0, 1);
    let text = m.to_string();
    print!("{m}{text}");
}
