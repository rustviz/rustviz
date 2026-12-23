#[derive(Debug)]
struct Player {
    name: String,
    health: i32,
}

fn weaker<'a>(a: &'a mut Player, b: &'a mut Player) -> &'a mut Player {
    if a.health < b.health {
        a
    } else {
        b
    }
}

fn main() {
    let mut knight = Player { name: String::from("Knight"), health: 40 };
    let mut wizard = Player { name: String::from("Wizard"), health: 25 };

    let target = weaker(&mut knight, &mut wizard);
    target.health += 20;
    println!("{} was healed", target.name);

    println!("{:?}", knight);
    println!("{:?}", wizard);
}
