enum State {
    Pending,
    Shipped(String),
    Delivered,
}

struct Order {
    id: u32,
    state: State,
}

impl Order {
    fn ship(&mut self, tracking: String) {
        self.state = State::Shipped(tracking);
    }

    fn describe(&self) -> String {
        match &self.state {
            State::Pending => format!("order {} is waiting", self.id),
            State::Shipped(tracking) => format!("order {} has number {}", self.id, tracking),
            State::Delivered => format!("order {} has arrived", self.id),
        }
    }
}

fn main() {
    let mut order = Order { id: 17, state: State::Pending };
    println!("{}", order.describe());

    let tracking = String::from("ZX-9");
    order.ship(tracking);
    println!("{}", order.describe());
    order.state = State::Delivered;
    println!("{}", order.describe());
}
