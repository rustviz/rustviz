#[derive(Debug, PartialEq)]
enum Hand {
    Rock,
    Paper,
    Scissors,
}

struct Score {
    player: u32,
    computer: u32,
}

fn beats(a: &Hand, b: &Hand) -> bool {
    match (a, b) {
        (Hand::Rock, Hand::Scissors) => true,
        (Hand::Paper, Hand::Rock) => true,
        (Hand::Scissors, Hand::Paper) => true,
        _ => false,
    }
}

fn main() {
    let mut score = Score { player: 0, computer: 0 };
    let rounds = vec![(Hand::Rock, Hand::Paper), (Hand::Scissors, Hand::Paper)];
    for (mine, theirs) in &rounds {
        if beats(mine, theirs) {
            score.player += 1;
        } else if mine != theirs {
            score.computer += 1;
        }
        println!("{:?} against {:?}", mine, theirs);
    }
    println!("{} : {}", score.player, score.computer);
}
