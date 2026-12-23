struct Board {
    rows: Vec<Vec<char>>,
    moves: u32,
}

fn find_free(board: &mut Board) {
    let rows = &board.rows;
    'rows: for row in rows {
        for cell in row {
            if *cell == ' ' {
                println!("there is a free cell");
                break 'rows;
            }
        }
    }
    board.moves += 1;
}
