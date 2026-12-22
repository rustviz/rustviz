use std::collections::HashMap;

fn main() {
    let mut rooms: HashMap<u32, String> = HashMap::new();
    let guests = vec![(1, String::from("Kim")), (2, String::from("Lee")), (1, String::from("Max"))];
    let mut moved_out = Vec::new();
    for (room, guest) in guests {
        if let Some(previous) = rooms.insert(room, guest) {
            println!("{previous} leaves {room}");
            moved_out.push(previous);
        }
    }
    println!("{} rooms, out: {moved_out:?}", rooms.len());
}
