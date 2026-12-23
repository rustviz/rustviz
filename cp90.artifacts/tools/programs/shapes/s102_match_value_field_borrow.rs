struct Player {
    name: String,
    lives: u32,
}

fn hit(mut player: Player) -> Player {
    let name = &player.name;
    match player.lives {
        0 => println!("{name} is out"),
        1 => println!("last chance, {name}"),
        _ => println!("{name} plays on"),
    }
    player.lives = player.lives.saturating_sub(1);
    player
}
