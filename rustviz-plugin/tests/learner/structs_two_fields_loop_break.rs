// Fixed error[E0499]: cannot borrow `hero` as mutable more than once at a time
struct Hero {
    health: u32,
    bag: Vec<String>,
}

fn main() {
    let mut hero = Hero { health: 4, bag: vec![String::from("potion"), String::from("rope")] };
    let health = &mut hero.health;
    let bag = &mut hero.bag;
    while let Some(item) = bag.pop() {
        if item == "potion" {
            *health += 10;
            break;
        }
        println!("{item} doesn't help");
    }
    println!("{} health, {} items", hero.health, hero.bag.len());
}
