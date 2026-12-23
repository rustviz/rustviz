fn main() {
    let answer;
    let mut guess = 1;
    loop {
        guess *= 3;
        if guess > 50 {
            answer = guess;
            break;
        }
    }
    println!("{answer}");
}
