fn place(board: &mut [[char; 3]; 3], row: usize, col: usize, mark: char) -> bool {
    let cell = &mut board[row][col];
    if *cell != ' ' {
        return false;
    }
    *cell = mark;
    board[row].iter().all(|c| *c == mark)
}

fn main() {
    let mut board = [[' '; 3]; 3];
    for col in [0, 1, 1, 2] {
        if place(&mut board, 0, col, 'x') {
            println!("row done");
            break;
        }
    }
    let top = board[0];
    println!("{top:?}");
}
