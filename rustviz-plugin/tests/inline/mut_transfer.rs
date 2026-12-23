struct Tank {
    level: u32,
    capacity: u32,
}

fn pour(from: &mut Tank, to: &mut Tank) -> u32 {
    let space = to.capacity - to.level;
    let amount = if from.level < space { from.level } else { space };
    from.level -= amount;
    to.level += amount;
    amount
}

fn main() {
    let mut big = Tank { level: 70, capacity: 100 };
    let mut small = Tank { level: 5, capacity: 30 };

    let moved = pour(&mut big, &mut small);
    println!("Poured {} liters", moved);
    println!("Big: {}/{}", big.level, big.capacity);
    println!("Small: {}/{}", small.level, small.capacity);
}
