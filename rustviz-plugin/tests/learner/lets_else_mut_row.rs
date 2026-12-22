#[derive(Clone, Copy)]
struct Cell {
    alive: bool,
    age: u32,
}
struct Board {
    cells: [[Cell; 3]; 2],
}
impl Board {
    fn row_mut(&mut self, r: usize) -> Option<&mut [Cell; 3]> {
        self.cells.get_mut(r)
    }
}
fn main() {
    let dead = Cell { alive: false, age: 0 };
    let mut board = Board { cells: [[dead; 3]; 2] };
    let Some(row) = board.row_mut(1) else {
        println!("no row");
        return;
    };
    row[0].alive = true;
    row[2] = Cell { age: 4, ..row[0] };
    let mut living = 0;
    for cell in board.cells.iter().flatten() {
        if !cell.alive {
            continue;
        }
        living += cell.age;
    }
    println!("{living} {}", dead.age);
}
