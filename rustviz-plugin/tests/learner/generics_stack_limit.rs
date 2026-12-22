struct Stack<T> {
    items: Vec<T>,
    limit: usize,
}
impl<T> Stack<T> {
    fn push(&mut self, item: T) -> Result<&mut T, T> {
        if self.items.len() == self.limit {
            return Err(item);
        }
        self.items.push(item);
        let top = self.items.last_mut();
        Ok(top.unwrap())
    }
}
fn main() {
    let mut stack = Stack { items: Vec::new(), limit: 1 };
    if let Ok(top) = stack.push(String::from("a")) {
        top.push('b');
    }
    match stack.push(String::from("c")) {
        Ok(top) => println!("on top: {top}"),
        Err(back) => println!("full, got {back} back"),
    }
    println!("{:?}", stack.items);
}
