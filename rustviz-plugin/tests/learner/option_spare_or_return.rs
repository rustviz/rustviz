fn refill(tank: String, spare: Option<String>) -> String {
    if tank.len() > 3 {
        return tank;
    }
    let Some(spare) = spare else {
        return tank;
    };
    println!("replacing {tank}");
    spare
}
fn main() {
    let tank = refill(String::from("low"), Some(String::from("full can")));
    println!("{tank}");
}
