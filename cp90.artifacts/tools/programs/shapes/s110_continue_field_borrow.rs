struct Playlist {
    songs: Vec<String>,
    played: u32,
}

fn play(playlist: &mut Playlist) {
    for song in &playlist.songs {
        if song.is_empty() {
            continue;
        }
        println!("playing {song}");
        playlist.played += 1;
    }
    playlist.songs.clear();
}
