struct Song {
    title: String,
    seconds: u32,
}

fn longest(songs: &[Song]) -> &Song {
    let mut longest = &songs[0];
    for song in songs {
        if song.seconds > longest.seconds {
            longest = song;
        }
    }
    longest
}

fn main() {
    let playlist = vec![
        Song { title: String::from("Morning Light"), seconds: 201 },
        Song { title: String::from("Long Road"), seconds: 412 },
        Song { title: String::from("Raindrops"), seconds: 188 },
    ];

    let song = longest(&playlist);
    println!("Longest: {} ({} s)", song.title, song.seconds);
    println!("The playlist has {} songs", playlist.len());
}
