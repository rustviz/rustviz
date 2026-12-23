struct GuessingGame {
    secret: i32,
    lives: i32,
}

fn play(game: &mut GuessingGame, guesses: &Vec<i32>) -> bool {
    for guess in guesses {
        if game.lives == 0 {
            println!("No lives left");
            break;
        }
        if *guess == game.secret {
            return true;
        }
        game.lives -= 1;
        println!("{} is wrong, {} lives left", guess, game.lives);
    }
    false
}

fn main() {
    let mut game = GuessingGame { secret: 7, lives: 3 };
    let guesses = vec![1, 5, 7, 9];
    let won = play(&mut game, &guesses);
    if won {
        println!("You won with {} lives left", game.lives);
    } else {
        println!("You lost, the number was {}", game.secret);
    }
}
