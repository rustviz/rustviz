// Fixed error[E0597]: `squares` does not live long enough
fn even_squares(limit: u32) -> impl Iterator<Item = u32> {
    let mut squares = Vec::new();
    for n in 1..=limit {
        if n % 2 == 0 {
            squares.push(n * n);
        }
    }
    squares.into_iter()
}

fn main() {
    let mut sum = 0;
    for square in even_squares(8) {
        if square > 40 {
            println!("too big: {square}");
            break;
        }
        sum += square;
    }
    println!("{sum}");
}
