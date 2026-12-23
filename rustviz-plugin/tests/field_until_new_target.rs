struct Track {
    title: String,
    seconds: u32,
}

fn longest(tracks: &[Track]) -> &str {
    let mut longest = &tracks[0];
    for track in tracks {
        if track.seconds > longest.seconds {
            longest = track;
        }
    }
    &longest.title
}

fn main() {
    let tracks = vec![
        Track { title: String::from("one"), seconds: 200 },
        Track { title: String::from("two"), seconds: 300 },
    ];
    let mut best = &tracks[0];
    println!("{}", best.title);
    if tracks[1].seconds > best.seconds {
        best = &tracks[1];
    }
    println!("{} {}", best.title, longest(&tracks));
}
