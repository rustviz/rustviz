struct Turn {
    total: u32,
    rolls: Vec<u32>,
}

fn play_turn(rolls: &[u32], goal: u32) -> Turn {
    let mut turn = Turn { total: 0, rolls: Vec::new() };
    for &roll in rolls {
        turn.rolls.push(roll);
        if roll == 1 {
            turn.total = 0;
            break;
        }
        turn.total += roll;
        if turn.total >= goal {
            break;
        }
    }
    turn
}

fn main() {
    let dice = [4, 6, 3, 1, 5];
    let turn = play_turn(&dice, 12);
    println!("Rolled {:?}", turn.rolls);
    println!("Points this turn: {}", turn.total);
}
