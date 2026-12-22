struct Token(u32);

impl Drop for Token {
    fn drop(&mut self) {
        println!("drop {}", self.0);
    }
}

fn main() {
    let mut token = Token(1);
    println!("first {}", token.0);
    token = Token(2);
    let token = Token(token.0 + 1);
    let _ = Token(9);
    let _kept = Token(10);
    println!("end {}", token.0);
}
