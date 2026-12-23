struct Song {
    title: String,
    seconds: u32,
}

fn main() {
    let mut song = Song {
        title: String::from("Blue Morning"),
        seconds: 215,
    };

    let reader = &song;
    let other = reader;
    println!("{} lasts {} seconds", reader.title, other.seconds);

    song.seconds += 5;
    song.title.push_str(" (live)");

    let again = &song;
    println!("{} lasts {} seconds", again.title, again.seconds);
}
