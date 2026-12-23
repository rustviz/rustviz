struct Song {
    title: String,
    artist: String,
    seconds: u32,
}

fn find_song<'a>(songs: &'a [Song], title: &str) -> Result<&'a Song, String> {
    for song in songs {
        if song.title == title {
            return Ok(song);
        }
    }
    Err(format!("No song called {}", title))
}

fn main() {
    let songs = vec![
        Song { title: "Harbor".to_string(), artist: "Mila".to_string(), seconds: 233 },
        Song { title: "Glass".to_string(), artist: "The Owls".to_string(), seconds: 305 },
    ];

    for wanted in ["Glass", "Smoke"] {
        match find_song(&songs, wanted) {
            Ok(song) => println!("{} by {} ({} s)", song.title, song.artist, song.seconds),
            Err(message) => println!("{}", message),
        }
    }
}
