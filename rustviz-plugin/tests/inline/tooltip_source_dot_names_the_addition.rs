struct Sum(String);
impl Sum { fn add(self) -> String { self.0 } }
fn main() {
    let s = Sum(String::new());
    let t = s.add();
    drop(t);
}
