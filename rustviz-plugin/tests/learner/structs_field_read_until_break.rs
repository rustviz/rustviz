struct Hero {
    health: u32,
    bag: Vec<String>,
}

fn main() {
    let mut hero = Hero { health: 4, bag: Vec::new() };
    let health = &hero.health;
    let mut tries = 0;
    loop {
        if *health > 3 {
            println!("fit");
            break;
        }
        tries += *health;
    }
    hero.health += tries;
    println!("{} {}", hero.health, hero.bag.len());
}
