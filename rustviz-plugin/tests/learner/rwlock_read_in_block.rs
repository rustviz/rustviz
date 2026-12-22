use std::sync::RwLock;

fn main() {
    let speed = RwLock::new(30);
    let too_slow = {
        let now = speed.read().unwrap();
        *now < 50
    };
    if too_slow {
        let mut change = speed.write().unwrap();
        *change = 50;
    }
    println!("{}", speed.read().unwrap());
}
