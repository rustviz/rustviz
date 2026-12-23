struct Playlist {
    songs: Vec<String>,
    current: usize,
}

fn skip(playlist: &mut Playlist) {
    playlist.current += 1;
    if playlist.current >= playlist.songs.len() {
        playlist.current = 0;
    }
}

fn now_playing(playlist: &Playlist) -> &String {
    &playlist.songs[playlist.current]
}

fn main() {
    let mut playlist = Playlist {
        songs: vec![String::from("Intro"), String::from("Sunrise")],
        current: 0,
    };

    println!("Playing {}", now_playing(&playlist));
    skip(&mut playlist);
    let song = now_playing(&playlist);
    println!("Playing {}", song);
    skip(&mut playlist);
    println!("Playing {}", now_playing(&playlist));
}
