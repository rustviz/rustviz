struct Player {
    name: String,
    weapon: Option<String>,
}

fn equip(player: &mut Player, weapon: String) -> Option<String> {
    player.weapon.replace(weapon)
}

fn main() {
    let mut player = Player {
        name: String::from("Robin"),
        weapon: None,
    };

    let bow = String::from("bow");
    let old = equip(&mut player, bow);
    println!("old weapon: {:?}", old);

    let old = equip(&mut player, String::from("sword"));
    println!("old weapon: {:?}", old);
    println!("{} now has {:?}", player.name, player.weapon);
}
