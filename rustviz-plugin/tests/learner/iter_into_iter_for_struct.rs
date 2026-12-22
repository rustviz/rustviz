struct Playlist {
    songs: Vec<String>,
}
impl IntoIterator for Playlist {
    type Item = String;
    type IntoIter = std::vec::IntoIter<String>;
    fn into_iter(self) -> Self::IntoIter {
        self.songs.into_iter()
    }
}
impl<'a> IntoIterator for &'a Playlist {
    type Item = &'a String;
    type IntoIter = std::slice::Iter<'a, String>;
    fn into_iter(self) -> Self::IntoIter {
        self.songs.iter()
    }
}
fn main() {
    let mix = Playlist { songs: vec![String::from("Hey"), String::from("Yo")] };
    for song in &mix {
        println!("{song}");
    }
    let mut kept = Vec::new();
    for song in mix {
        if song.len() > 2 {
            kept.push(song);
        }
    }
    println!("{kept:?}");
}
