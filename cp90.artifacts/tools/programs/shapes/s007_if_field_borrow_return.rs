struct Player {
    name: String,
    lives: u32,
}

fn hit(mut player: Player) {
    let name = &player.name;
    if player.lives == 0 {
        println!("{name} is out");
        return;
    }
    player.lives -= 1;
    println!("{} has {} lives", player.name, player.lives);
}
