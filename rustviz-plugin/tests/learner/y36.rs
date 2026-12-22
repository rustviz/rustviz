struct Game {
    score: i32,
    lives: i32,
}
impl Game {
    fn hit(&mut self) -> Option<&mut i32> {
        if self.lives == 0 {
            return None;
        }
        self.lives -= 1;
        Some(&mut self.score)
    }
}
fn main() {
    let mut g = Game { score: 0, lives: 1 };
    let r = g.hit();
    println!("hit");
    if let Some(s) = r {
        *s += 10;
    }
    println!("{} {}", g.score, g.lives);
}
