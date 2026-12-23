struct Profile {
    email: Option<String>,
    visits: u32,
}

fn greet(profile: &mut Profile) {
    if let Some(email) = &profile.email {
        println!("hello {email}");
        profile.visits += 1;
    } else {
        println!("please add an email");
    }
    profile.email = None;
}
