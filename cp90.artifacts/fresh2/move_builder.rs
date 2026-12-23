struct Pizza {
    size: u32,
    toppings: Vec<String>,
}

impl Pizza {
    fn new(size: u32) -> Pizza {
        Pizza { size, toppings: Vec::new() }
    }

    fn topping(mut self, name: &str) -> Pizza {
        self.toppings.push(name.to_string());
        self
    }
}

fn eat(pizza: Pizza) {
    println!("Eating a {} cm pizza", pizza.size);
}

fn main() {
    let plain = Pizza::new(30);
    let pizza = plain.topping("cheese").topping("basil");
    println!("Toppings: {}", pizza.toppings.join(", "));
    eat(pizza);

    let pizza = Pizza::new(20);
    eat(pizza);
}
