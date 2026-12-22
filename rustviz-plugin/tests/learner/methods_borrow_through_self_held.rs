struct Board {
    cells: Vec<i32>,
    moves: u32,
}

impl Board {
    fn bump(&mut self, at: usize) {
        let cell = &mut self.cells[at];
        if *cell > 8 {
            return;
        }
        *cell += 1;
        self.moves += 1;
    }
}

fn main() {
    let mut board = Board { cells: vec![8, 1], moves: 0 };
    board.bump(0);
    board.bump(0);
    println!("{} {}", board.cells[0], board.moves);
}
