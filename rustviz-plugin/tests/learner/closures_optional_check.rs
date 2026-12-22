struct Field {
    value: String,
    check: Option<Box<dyn Fn(&str) -> bool>>,
}
impl Field {
    fn submit(self) -> Result<String, String> {
        if let Some(check) = &self.check {
            if !check(&self.value) {
                return Err(self.value);
            }
        }
        Ok(self.value)
    }
}

fn main() {
    let min = 3;
    let long_enough: Box<dyn Fn(&str) -> bool> = Box::new(move |text| text.len() >= min);
    let name = Field { value: String::from("Al"), check: Some(long_enough) };
    let city = Field { value: String::from("Oslo"), check: None };
    println!("{:?}", name.submit());
    println!("{:?}", city.submit());
}
