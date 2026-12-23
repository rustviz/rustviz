fn fee(age: u32) -> u32 {
    let fee;
    let label;
    match age {
        0..=5 => return 0,
        6..=17 => {
            fee = 5;
            label = String::from("child");
        }
        _ => {
            fee = 9;
            label = String::from("adult");
        }
    }
    println!("{label} pays {fee}");
    fee
}
