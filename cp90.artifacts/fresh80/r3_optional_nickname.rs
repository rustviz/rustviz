struct Profile {
    name: String,
    nickname: Option<String>,
}

fn display_name(profile: Profile) -> String {
    if let Some(nickname) = profile.nickname {
        return nickname;
    }
    profile.name
}

fn main() {
    let first = Profile {
        name: String::from("Alexander"),
        nickname: Some(String::from("Sasha")),
    };
    let second = Profile {
        name: String::from("Beatriz"),
        nickname: None,
    };

    println!("{}", display_name(first));
    println!("{}", display_name(second));
}
