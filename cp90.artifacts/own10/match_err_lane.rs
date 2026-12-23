#[derive(Debug)]
struct Song {
    title: String,
}

fn find<'a>(songs: &'a [Song], title: &str) -> Result<&'a Song, String> {
    for song in songs {
        if song.title == title {
            return Ok(song);
        }
    }
    Err(format!("no {title}"))
}

fn main() {
    let songs = vec![Song { title: String::from("Blue") }];
    match find(&songs, "Red") {
        Ok(song) => println!("found {song:?}"),
        Err(why) => {
            println!("{why}");
            println!("try again");
        }
    }
    println!("{}", songs.len());
}
