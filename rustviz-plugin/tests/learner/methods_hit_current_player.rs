struct Player {
    name: String,
    lives: u32,
    best: Option<u32>,
}
struct Game {
    players: Vec<Player>,
    turn: usize,
}
impl Game {
    fn current(&mut self) -> &mut Player {
        let n = self.players.len();
        &mut self.players[self.turn % n]
    }
    fn hit(&mut self) -> Option<&String> {
        let player = self.current();
        player.lives = player.lives.checked_sub(1)?;
        self.turn += 1;
        self.players.iter().find(|p| p.lives == 0).map(|p| &p.name)
    }
}
fn main() {
    let ana = Player { name: String::from("Ana"), lives: 1, best: Some(3) };
    let mut game = Game { players: vec![ana], turn: 0 };
    if let Some(out) = game.hit() {
        println!("{out} is out");
    }
    println!("{:?} {}", game.players[0].best, game.turn);
}
