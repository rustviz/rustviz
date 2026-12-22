struct Stack {
    v: Vec<i32>,
}
impl Stack {
    fn top(&mut self) -> &mut i32 {
        if self.v.is_empty() {
            self.v.push(0);
        }
        self.v.last_mut().unwrap()
    }
}
fn main() {
    let mut s = Stack { v: Vec::new() };
    let t = s.top();
    *t = 4;
    println!("{:?}", s.v);
}
