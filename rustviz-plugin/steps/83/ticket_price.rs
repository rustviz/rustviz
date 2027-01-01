fn price(age: u32, student: bool, weekend: bool) -> u32 {
    if age < 6 || age >= 65 {
        0
    } else if student && !weekend {
        5
    } else {
        10
    }
}

fn main() {
    let cost = price(19, true, false);
    println!("A ticket costs {cost} dollars.");
}
