struct Cart {
    coupon: Option<String>,
}

impl Cart {
    fn stamp(&mut self) {
        match &mut self.coupon {
            Some(code) => {
                code.push('!');
                println!("{code}");
            }
            None => self.coupon = Some(String::from("NEW")),
        }
        println!("{:?}", self.coupon);
    }
}

fn main() {
    let mut cart = Cart { coupon: None };
    for _ in 0..2 {
        cart.stamp();
    }
}
