fn letters(home: bool, who: String) -> String {
    match home {
        true => format!("Welcome back, {who}"),
        false => format!("Dear {who}"),
    }
}

fn parcel(label: String, contents: String) {}

fn post(wrap: bool, gift: String, paper: String) {
    parcel(
        format!("for {gift}"),
        if wrap { format!("{paper}: {gift}") } else { gift },
    );
}

fn renew(again: bool, mut code: String, next: String) {
    code = if again { format!("{code}!") } else { next };
    println!("{code}");
}
