struct Playlist {
    songs: Vec<String>,
}

impl Playlist {
    fn new() -> Self {
        Playlist { songs: Vec::new() }
    }

    fn add(&mut self, song: String) {
        self.songs.push(song);
    }

    fn first(&self) -> Option<&String> {
        self.songs.first()
    }
}

fn main() {
    let mut playlist = Playlist::new();
    let opener = String::from("Sunrise");
    playlist.add(opener);
    playlist.add(String::from("Harbour"));

    if let Some(song) = playlist.first() {
        println!("Starting with {}", song);
    }
    println!("{} songs in total", playlist.songs.len());
}
