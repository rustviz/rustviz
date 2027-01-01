enum Day {
    Weekday,
    Saturday,
    Sunday,
}

fn runs(day: Day, hour: u32, express: bool) -> bool {
    let weekend = match day {
        Day::Weekday => false,
        Day::Saturday => true,
        Day::Sunday => true,
    };
    if hour < 6 || hour >= 22 {
        false
    } else if express && weekend {
        false
    } else {
        !express || hour < 10 || hour >= 16
    }
}

fn main() {
    let today = runs(Day::Saturday, 10, false);
    let tomorrow = runs(Day::Sunday, 7, true);
    let monday = runs(Day::Weekday, 8, true);
    println!("{today}, {tomorrow}, {monday}");
}
