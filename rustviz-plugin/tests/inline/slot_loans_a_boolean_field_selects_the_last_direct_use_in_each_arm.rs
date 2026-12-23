struct Cell {
    alive: bool,
    age: u32,
}
fn show(cell: &Cell) {
    if cell.alive {
        println!("{}", cell.age);
    }
}
fn main() {
    show(&Cell { alive: true, age: 3 });
}
