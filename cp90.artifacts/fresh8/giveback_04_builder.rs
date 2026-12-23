struct Pizza {
    size: u32,
    toppings: Vec<String>,
}

impl Pizza {
    fn new(size: u32) -> Pizza {
        Pizza {
            size,
            toppings: Vec::new(),
        }
    }

    fn topping(mut self, name: &str) -> Pizza {
        self.toppings.push(name.to_string());
        self
    }
}

fn main() {
    let plain = Pizza::new(30);
    let pizza = plain.topping("tomato").topping("basil");
    println!("{} cm with {:?}", pizza.size, pizza.toppings);

    let toppings = pizza.toppings;
    for topping in toppings {
        println!("{}", topping);
    }
}
