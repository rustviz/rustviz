fn at_least<'a>(limit: &'a u32) -> impl Fn(&u32) -> bool + 'a {
    move |n| n >= limit
}

fn main() {
    let limit = 18;
    let ages = vec![12, 18, 40];
    let is_adult = at_least(&limit);
    let mut adults = 0;
    for age in &ages {
        if is_adult(age) {
            adults += 1;
        }
    }
    println!("{adults} of {} are {limit} or older", ages.len());
}
