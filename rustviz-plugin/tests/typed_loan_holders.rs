struct Pair<'a> {
    left: &'a String,
    right: &'a String,
}

enum Choice<'a> {
    Left(&'a String),
    Right(&'a String),
}

fn same_name(seed: &str, left: bool) {
    if left {
        let holder = seed;
        println!("{holder}");
    } else {
        let holder = seed;
        println!("{holder}");
    }
}

fn projected() {
    let owner = String::from("seed");
    let seed = &owner;
    let pair = Pair { left: seed, right: seed };
    println!("{} {}", pair.left, pair.right);
}

fn variants(left: bool) {
    let owner = String::from("seed");
    let seed = &owner;
    let choice = if left { Choice::Left(seed) } else { Choice::Right(seed) };
    match choice {
        Choice::Left(value) => println!("{value}"),
        Choice::Right(value) => println!("{value}"),
    }
}

fn main() {
    let owner = String::from("seed");
    same_name(&owner, true);
    same_name(&owner, false);
    projected();
    variants(true);
    variants(false);
}
