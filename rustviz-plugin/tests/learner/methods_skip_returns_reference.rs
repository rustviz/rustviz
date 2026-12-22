struct Player {
    songs: Vec<String>,
    current: usize,
}

impl Player {
    fn skip(&mut self) -> Option<&String> {
        if self.current + 1 < self.songs.len() {
            self.current += 1;
        } else {
            self.current = 0;
        }
        self.songs.get(self.current)
    }
}

fn main() {
    let songs = vec![String::from("Yesterday"), String::from("Imagine")];
    let mut player = Player { songs, current: 0 };
    if let Some(song) = player.skip() {
        println!("now {song}");
    }
    let song = player.skip().cloned();
    player.songs.clear();
    println!("{song:?} {}", player.current);
}
