use std::ops::{Index, IndexMut};
struct Grid {
    width: usize,
    cells: Vec<char>,
}
impl Index<(usize, usize)> for Grid {
    type Output = char;
    fn index(&self, (row, col): (usize, usize)) -> &char {
        &self.cells[row * self.width + col]
    }
}
impl IndexMut<(usize, usize)> for Grid {
    fn index_mut(&mut self, at: (usize, usize)) -> &mut char {
        let i = at.0 * self.width + at.1;
        &mut self.cells[i]
    }
}
fn main() {
    let mut grid = Grid { width: 2, cells: vec!['.'; 4] };
    grid[(0, 1)] = '#';
    let corner = &mut grid[(1, 1)];
    *corner = '@';
    let seen = grid[(0, 1)];
    println!("{seen} {}", grid[(1, 1)]);
}
