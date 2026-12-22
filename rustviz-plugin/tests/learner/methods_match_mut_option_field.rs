struct Player {
    name: String,
    weapon: Option<String>,
}
impl Player {
    fn upgrade(&mut self) {
        match &mut self.weapon {
            Some(w) => w.push_str(" of fire"),
            None => self.weapon = Some(String::from("stick")),
        }
        self.name.push('!');
    }
}
fn main() {
    let mut hero = Player { name: String::from("Ana"), weapon: None };
    hero.upgrade();
    hero.upgrade();
    println!("{} has {:?}", hero.name, hero.weapon);
}
