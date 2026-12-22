struct Question {
    text: String,
    answer: u32,
}

struct Quiz {
    questions: Vec<Question>,
    score: u32,
}

fn main() {
    let sum = Question { text: String::from("2 + 2"), answer: 4 };
    let product = Question { text: String::from("3 * 3"), answer: 9 };
    let mut quiz = Quiz { questions: vec![sum, product], score: 0 };
    let replies = [4, 8];
    for (question, reply) in quiz.questions.iter().zip(replies) {
        if question.answer == reply {
            quiz.score += 1;
        } else {
            println!("{} is not {reply}", question.text);
        }
    }
    quiz.questions.clear();
    println!("score {}", quiz.score);
}
