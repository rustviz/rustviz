enum Door {
    Open,
    Locked(String),
    Broken,
}

struct House {
    door: Door,
}

impl House {
    fn unlock(&mut self, key: &str) {
        self.door = match std::mem::replace(&mut self.door, Door::Broken) {
            Door::Locked(code) if code == key => Door::Open,
            other => other,
        };
    }
}

fn main() {
    let mut house = House { door: Door::Locked(String::from("42")) };
    house.unlock("42");
    println!("{}", matches!(house.door, Door::Open));
}
