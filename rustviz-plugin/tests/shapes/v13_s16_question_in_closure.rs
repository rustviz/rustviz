// shape: closures: a ? inside a closure returning Result.
// Found by ver13 (probes/shapes/s16_question_in_closure.rs); class NC2.
use std::num::ParseIntError;

fn main() {
    let parse_double = |s: &str| -> Result<i32, ParseIntError> {
        let n = s.parse::<i32>()?;
        Ok(n * 2)
    };
    let input = String::from("21");
    let r = parse_double(&input);
    println!("{:?} {input}", r);
}
