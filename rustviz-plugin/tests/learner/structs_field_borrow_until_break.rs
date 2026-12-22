struct Hero {
    health: u32,
    bag: Vec<String>,
}

fn main() {
    let mut hero = Hero { health: 4, bag: Vec::new() };
    let health = &mut hero.health;
    loop {
        if *health > 9 {
            *health = 9;
            break;
        }
        *health += 3;
    }
    println!("{} {}", hero.health, hero.bag.len());
}
