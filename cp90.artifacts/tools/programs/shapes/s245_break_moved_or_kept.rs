fn take_turns(players: Vec<String>, best: &mut Vec<String>) -> bool {
    for player in players {
        if player.is_empty() {
            return false;
        }
        if player.len() > 8 {
            best.push(player);
            break;
        }
        println!("{player} plays");
    }
    true
}
