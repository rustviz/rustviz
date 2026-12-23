struct Song {
    title: String,
    seconds: u32,
}

fn main() {
    let songs = vec![
        Song { title: String::from("Spark"), seconds: 150 },
        Song { title: String::from("Canyon"), seconds: 420 },
        Song { title: String::from("Willow"), seconds: 260 },
    ];
    let mut short: Vec<&Song> = Vec::new();
    let mut long: Vec<&Song> = Vec::new();

    for song in &songs {
        if song.seconds < 240 {
            short.push(song);
        } else {
            long.push(song);
        }
    }

    println!("{} short, {} long", short.len(), long.len());
    let mut longest = long[0];
    for song in long {
        if song.seconds > longest.seconds {
            longest = song;
        }
    }
    println!("The longest is {}", longest.title);
}
