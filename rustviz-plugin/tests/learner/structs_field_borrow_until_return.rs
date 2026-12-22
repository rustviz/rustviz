struct Hero {
    health: u32,
    bag: Vec<String>,
}

fn main() {
    let mut hero = Hero { health: 4, bag: Vec::new() };
    let health = &mut hero.health;
    if *health > 9 {
        *health = 9;
        println!("{}", hero.bag.len());
        return;
    }
    *health += 3;
    println!("{} {}", hero.health, hero.bag.len());
}
