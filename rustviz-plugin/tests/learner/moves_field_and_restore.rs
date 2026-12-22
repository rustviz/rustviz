struct Player {
    name: String,
    weapon: String,
}
fn main() {
    let mut player = Player {
        name: String::from("Kim"),
        weapon: String::from("sword"),
    };
    let old = player.weapon;
    println!("{} drops {old}", player.name);
    player.weapon = String::from("bow");
    show(&player);
    let Player { name, .. } = player;
    println!("bye {name}");
}
fn show(p: &Player) {
    println!("{} has {}", p.name, p.weapon);
}
