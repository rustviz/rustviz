fn sum(values: &[i32]) -> i32 {
    let mut total = 0;
    for value in values {
        total += value;
    }
    total
}

fn main() {
    let rainfall = vec![4, 0, 12, 7, 3, 0, 9];
    let weekdays = &rainfall[..5];
    let weekend = &rainfall[5..];

    let wet = sum(weekdays);
    println!("Weekdays: {} mm", wet);
    if sum(weekend) > wet {
        println!("The weekend was wetter than the week");
    }

    println!("{} days on record", weekdays.len() + weekend.len());
    drop(rainfall);
}
