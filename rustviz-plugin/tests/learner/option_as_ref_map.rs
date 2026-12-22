struct Profile {
    bio: Option<String>,
}
fn main() {
    let profile = Profile { bio: Some(String::from("I like tea")) };
    let length = profile.bio.as_ref().map(|b| b.len());
    println!("{length:?}");
    let bio = profile.bio.as_deref().unwrap_or("none");
    println!("{bio}");
    let loud = profile.bio.map(|b| b.to_uppercase());
    println!("{loud:?}");
}
