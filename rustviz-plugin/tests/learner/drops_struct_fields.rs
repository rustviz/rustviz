struct Door(&'static str);
impl Drop for Door {
    fn drop(&mut self) {
        println!("closing {}", self.0);
    }
}
struct House {
    front: Door,
    back: Option<Door>,
}
fn main() {
    let shed = Door("shed");
    let mut house = House { front: Door("front"), back: Some(Door("back")) };
    if let Some(back) = house.back.take() {
        println!("open {}", back.0);
    }
    house.front = Door("new front");
    drop(shed);
    println!("bye {}", house.front.0);
}
