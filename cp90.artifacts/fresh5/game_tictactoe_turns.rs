#[derive(Debug, Clone, Copy, PartialEq)]
enum Mark {
    X,
    O,
}

struct TicTacToe {
    board: Vec<Option<Mark>>,
    turn: Mark,
}

impl TicTacToe {
    fn play(&mut self, cell: usize) {
        if self.board[cell].is_none() {
            self.board[cell] = Some(self.turn);
            self.turn = match self.turn {
                Mark::X => Mark::O,
                Mark::O => Mark::X,
            };
        }
    }

    fn row_winner(&self, row: usize) -> Option<Mark> {
        let cells = &self.board[row * 3..row * 3 + 3];
        let first = cells[0]?;
        if cells.iter().all(|c| *c == Some(first)) { Some(first) } else { None }
    }
}

fn main() {
    let mut game = TicTacToe { board: vec![None; 9], turn: Mark::X };
    game.play(0);
    game.play(3);
    println!("Winner of row 0: {:?}", game.row_winner(0));
}
