fn main() {
    let order = Some(String::from("tea"));
    let in_stock = false;
    let served = match order {
        Some(drink) => {
            let label = format!("cup of {drink}");
            if in_stock { label } else { drink }
        }
        None => {
            let note = String::from("water");
            println!("nothing ordered");
            note
        }
    };
    println!("{served}");
}
