struct Basket {
    items: Option<Vec<String>>,
}

impl Basket {
    fn add(&mut self, item: String) -> usize {
        match &mut self.items {
            Some(list) => {
                list.push(item);
                list.len()
            }
            None => {
                self.items = Some(vec![item]);
                1
            }
        }
    }
}

fn main() {
    let mut basket = Basket { items: None };
    basket.add(String::from("pear"));
    println!("{}", basket.add(String::from("fig")));
}
