struct Song {
    title: String,
    artist: String,
}
impl Song {
    fn rename(&mut self, title: String) -> bool {
        if title.is_empty() {
            return false;
        }
        self.title = title;
        true
    }
}
fn main() {
    let mut song = Song { title: String::from("Help"), artist: String::from("Beatles") };
    let ok = song.rename(String::from("Yesterday"));
    if ok {
        song.artist = String::from("The Beatles");
    }
    let Song { title, artist } = song;
    println!("{title} by {artist}");
}
