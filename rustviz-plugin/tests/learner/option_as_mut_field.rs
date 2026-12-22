struct Team {
    captain: Option<String>,
    wins: u32,
}
impl Team {
    fn promote(&mut self) {
        if let Some(name) = self.captain.as_mut() {
            name.insert_str(0, "Sir ");
            self.wins += 1;
        } else {
            self.captain = Some(String::from("Nobody"));
        }
    }
}
fn main() {
    let mut team = Team { captain: Some(String::from("Jo")), wins: 0 };
    team.promote();
    println!("{:?} {}", team.captain, team.wins);
}
