enum Direction {
    North,
    South,
}

struct Room {
    name: String,
    north: Option<usize>,
    south: Option<usize>,
}

impl Room {
    fn exit(&self, direction: &Direction) -> Option<usize> {
        match direction {
            Direction::North => self.north,
            Direction::South => self.south,
        }
    }
}

fn main() {
    let rooms = vec![
        Room { name: String::from("Hall"), north: Some(1), south: None },
        Room { name: String::from("Kitchen"), north: None, south: Some(0) },
    ];
    let mut current = 0;

    for direction in [Direction::North, Direction::North, Direction::South] {
        match rooms[current].exit(&direction) {
            Some(next) => current = next,
            None => println!("There is a wall."),
        }
        println!("You are in the {}", rooms[current].name);
    }
}
