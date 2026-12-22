struct Player {
    name: String,
    weapon: String,
}

fn swap_weapon(player: &mut Player, new_weapon: String) -> String {
    let old = std::mem::replace(&mut player.weapon, new_weapon);
    println!("{} drops {}", player.name, old);
    old
}

fn main() {
    let mut hero = Player { name: String::from("Kit"), weapon: String::from("stick") };
    let stick = swap_weapon(&mut hero, String::from("sword"));
    println!("{} has {}, not {}", hero.name, hero.weapon, stick);
}
