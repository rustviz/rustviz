fn count_equal<T: PartialEq>(items: &[T], wanted: &T) -> usize {
    let mut count = 0;
    for item in items {
        if item == wanted {
            count += 1;
        }
    }
    count
}

fn position<T>(items: &[T], wanted: T) -> Option<usize>
where
    T: PartialEq,
{
    for (index, item) in items.iter().enumerate() {
        if *item == wanted {
            return Some(index);
        }
    }
    None
}

fn main() {
    let votes = vec!["yes", "no", "yes", "yes"];
    let yes = count_equal(&votes, &"yes");
    println!("{} of {} said yes", yes, votes.len());
    if let Some(index) = position(&votes, "no") {
        println!("the first no is at {}", index);
    }
}
