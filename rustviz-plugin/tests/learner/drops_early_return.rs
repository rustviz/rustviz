struct Lock {
    door: String,
}

impl Drop for Lock {
    fn drop(&mut self) {
        println!("unlock {}", self.door);
    }
}

fn enter(door: &str, code: i32) -> bool {
    let lock = Lock { door: String::from(door) };
    if code != 42 {
        println!("wrong code for {}", lock.door);
        return false;
    }
    let inner = Lock { door: String::from("vault") };
    println!("open {} {}", lock.door, inner.door);
    true
}

fn main() {
    let ok = enter("front", 42);
    println!("{}", ok);
}
