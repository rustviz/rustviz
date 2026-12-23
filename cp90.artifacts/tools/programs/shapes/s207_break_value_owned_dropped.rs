fn boil(water: String) -> u32 {
    let mut degrees = 20;
    let end = loop {
        degrees += 20;
        if degrees >= 100 {
            drop(water);
            break degrees;
        }
        println!("{water} at {degrees}");
    };
    println!("boiled at {end}");
    end
}
