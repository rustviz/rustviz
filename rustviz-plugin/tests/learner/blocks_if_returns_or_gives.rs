// Fixed error[E0384]: cannot assign twice to immutable variable `price`
fn ticket(age: u32, member: bool) -> u32 {
    let price = if age < 6 {
        return 0;
    } else if member {
        8
    } else {
        12
    };
    println!("age {age}: {price}");
    price
}

fn main() {
    let mut sum = 0;
    for (age, member) in [(4, false), (30, true), (41, false)] {
        sum += ticket(age, member);
    }
    println!("{sum}");
}
