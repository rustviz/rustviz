// Fixed error[E0716]: temporary value dropped while borrowed
fn main() {
    let coins = 14;
    let exact;
    let amount: &str = if coins < 3 {
        "a few"
    } else {
        exact = format!("{coins} pieces of");
        exact.as_str()
    };
    println!("you find {amount} gold");
    if amount.len() > 5 {
        println!("quite a lot");
    }
}
