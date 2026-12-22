fn main() {
    let mut fuel = 5;
    let mut burn = |amount| {
        if amount > fuel {
            return false;
        }
        fuel -= amount;
        true
    };
    let mut trips = 0;
    while burn(2) {
        trips += 1;
    }
    println!("{trips} trips, {fuel} left");
}
