struct Ship {
    captain: Option<String>,
}
impl Ship {
    fn rename(&mut self) {
        if let Some(name) = self.captain.as_mut() {
            name.push('!');
        }
    }
}
fn main() {
    let mut s = Ship { captain: Some(String::from("Ada")) };
    s.rename();
}
