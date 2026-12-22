struct Player {
    song: Option<String>,
}

impl Player {
    fn toggle(&mut self) {
        self.song = match self.song.take() {
            Some(title) => {
                println!("stopping {title}");
                None
            }
            None => Some(String::from("Clair de Lune")),
        };
    }
}

fn main() {
    let mut player = Player { song: None };
    player.toggle();
    player.toggle();
    println!("{}", player.song.is_none());
}
