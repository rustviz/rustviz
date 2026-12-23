struct Board {
    cells: [char; 9],
}

impl Board {
    fn new() -> Board {
        Board { cells: [' '; 9] }
    }

    fn place(&mut self, index: usize, mark: char) -> Result<(), String> {
        if index >= 9 {
            return Err(format!("There is no cell {}", index));
        }
        if self.cells[index] != ' ' {
            return Err(String::from("Cell is already taken"));
        }
        self.cells[index] = mark;
        Ok(())
    }
}

fn main() {
    let mut board = Board::new();
    let moves = [(4, 'X'), (0, 'O'), (4, 'O')];
    for (index, mark) in moves {
        match board.place(index, mark) {
            Ok(()) => println!("{} played {}", mark, index),
            Err(message) => println!("Error: {}", message),
        }
    }
    println!("{:?}", board.cells);
}
