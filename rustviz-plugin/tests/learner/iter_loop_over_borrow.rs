// Fixed error[E0382]: borrow of moved value: `playlist`
fn main() {
    let playlist = vec![String::from("Intro"), String::from("Skit"), String::from("Finale")];
    let mut played = 0;
    for song in &playlist {
        if song == "Skit" {
            continue;
        }
        println!("playing {song}");
        played += 1;
    }
    println!("{played} of {} songs", playlist.len());
}
