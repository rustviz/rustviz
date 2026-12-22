struct Song {
    title: String,
    album: Option<String>,
}

impl Song {
    fn show(&self) -> String {
        if let Some(album) = &self.album {
            return format!("{} ({album})", self.title);
        }
        self.title.clone()
    }
}

fn main() {
    for album in [None, Some(String::from("Blue"))] {
        let song = Song { title: String::from("River"), album };
        println!("{}", song.show());
    }
}
