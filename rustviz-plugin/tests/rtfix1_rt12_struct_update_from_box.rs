struct Profile {
    name: String,
    level: u32,
    active: bool,
}

fn main() {
    let boxed = Box::new(Profile {
        name: String::from("Lin"),
        level: 1,
        active: true,
    });
    let promoted = Profile {
        level: 2,
        ..*boxed
    };
    println!(
        "{} lvl {} active={} (was {})",
        promoted.name, promoted.level, promoted.active, boxed.level
    );
}
