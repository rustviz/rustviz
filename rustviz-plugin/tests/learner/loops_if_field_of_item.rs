struct Cell {
    alive: bool,
    age: u32,
}
fn main() {
    let cells = [Cell { alive: true, age: 3 }, Cell { alive: false, age: 4 }];
    for cell in &cells {
        if cell.alive {
            println!("{}", cell.age);
        }
    }
}
