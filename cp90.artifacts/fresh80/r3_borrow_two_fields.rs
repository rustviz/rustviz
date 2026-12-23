struct Player {
    name: String,
    health: i32,
    items: Vec<String>,
}

fn main() {
    let mut player = Player {
        name: String::from("Rook"),
        health: 80,
        items: vec![String::from("map")],
    };

    let name = &player.name;
    let items = &mut player.items;
    items.push(String::from("lamp"));
    println!("{} carries {} items", name, items.len());

    player.health -= 15;
    println!("{} has {} health left", player.name, player.health);
}
