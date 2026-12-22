// Fixed error[E0382]: borrow of partially moved value: `pet.nickname`
struct Pet {
    name: String,
    nickname: Option<String>,
}

fn main() {
    let pets = vec![
        Pet { name: String::from("Rex"), nickname: Some(String::from("Rexy")) },
        Pet { name: String::from("Tom"), nickname: None },
    ];
    for pet in pets {
        match &pet.nickname {
            Some(short) => println!("{short}!"),
            None => println!("{}!", pet.name),
        }
        let has_short = pet.nickname.is_some();
        println!("{} {has_short}", pet.name);
    }
}
