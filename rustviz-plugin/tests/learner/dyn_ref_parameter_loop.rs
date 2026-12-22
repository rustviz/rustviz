trait Price {
    fn cents(&self) -> u32;
}

struct Pen(u32);

impl Price for Pen {
    fn cents(&self) -> u32 {
        self.0
    }
}

fn show(item: &dyn Price) {
    if item.cents() == 0 {
        println!("free");
        return;
    }
    println!("{}", item.cents());
}

fn main() {
    let pens = [Pen(0), Pen(120)];
    for pen in &pens {
        show(pen);
    }
}
