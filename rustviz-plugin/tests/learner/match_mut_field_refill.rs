struct Player {
    weapon: Option<String>,
}
impl Player {
    fn upgrade(&mut self) {
        match &mut self.weapon {
            Some(w) => {
                w.push('!');
            }
            None => self.weapon = Some(String::from("stick")),
        }
    }
}
fn main() {
    let mut hero = Player { weapon: None };
    hero.upgrade();
}
