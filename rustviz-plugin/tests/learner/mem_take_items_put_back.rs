// Fixed error[E0502]: cannot borrow `*self` as mutable because it is also borrowed as immutable
struct Cart {
    items: Vec<u32>,
    total: u32,
}

impl Cart {
    fn add(&mut self, price: u32) {
        self.total += if price > 100 { price - 10 } else { price };
    }

    fn recount(&mut self) {
        self.total = 0;
        let items = std::mem::take(&mut self.items);
        for price in &items {
            self.add(*price);
        }
        self.items = items;
    }
}

fn main() {
    let mut cart = Cart { items: vec![20, 150], total: 0 };
    cart.recount();
    println!("{} for {} items", cart.total, cart.items.len());
}
