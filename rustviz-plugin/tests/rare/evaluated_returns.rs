fn vertical(a: u32, b: u32) -> bool {
    a > 1
        && b > 2
}

fn horizontal(a: u32, b: u32) -> bool {
    a > 1 && b > 2
}

fn several(choice: u8) -> u32 {
    match choice {
        0 => 2,
        1 => 3,
        _ => 5,
    }
}

fn other_source(choice: u8) -> u32 {
    match choice {
        0 => 2,
        1 => 3,
        _ => several(choice),
    }
}

fn separate(choice: u8) -> u32 {
    if choice < 4 { return 2; }
    3
}

fn main() {}
