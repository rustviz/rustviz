use std::ops::Index;
struct Scoreboard {
    names: Vec<String>,
    points: [u32; 3],
}
impl Index<&str> for Scoreboard {
    type Output = u32;
    fn index(&self, name: &str) -> &u32 {
        for (i, n) in self.names.iter().enumerate() {
            if n == name {
                return &self.points[i];
            }
        }
        &0
    }
}
fn main() {
    let names = vec![String::from("ana"), String::from("bo")];
    let mut board = Scoreboard { names, points: [3, 5, 0] };
    let before = &board["bo"];
    println!("{before}");
    board.points[1] = 9;
    let who = board.names.swap_remove(0);
    println!("{who} {}", board["bo"]);
}
