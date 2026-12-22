struct Level {
    name: &'static str,
    points: u32,
}
const LEVELS: [Level; 2] = [
    Level { name: "bronze", points: 10 },
    Level { name: "gold", points: 50 },
];

fn level_for(points: u32) -> Option<&'static str> {
    let mut best = None;
    for level in LEVELS {
        if points >= level.points {
            best = Some(level.name);
        }
    }
    best
}

fn main() {
    let name = level_for(20).unwrap_or("none");
    println!("{name}");
}
