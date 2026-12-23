struct Player {
    name: String,
    health: i32,
    alive: bool,
}

fn take_damage(player: &mut Player, damage: i32) {
    player.health -= damage;
    if player.health <= 0 {
        player.health = 0;
        player.alive = false;
    }
}

fn main() {
    let mut hero = Player { name: String::from("Rana"), health: 50, alive: true };
    let hits = [12, 25, 20];

    for hit in hits {
        take_damage(&mut hero, hit);
        println!("{} has {} health", hero.name, hero.health);
        if !hero.alive {
            println!("Game over");
            break;
        }
    }
}
