struct User {
    email: Option<String>,
}
fn domain(user: &User) -> Result<&str, String> {
    let email = user.email.as_ref().ok_or(String::from("no email"))?;
    let (_, domain) = email.split_once('@').ok_or("no @ sign")?;
    Ok(domain)
}
fn main() {
    let user = User { email: Some(String::from("kim@site.org")) };
    match domain(&user) {
        Ok(name) => println!("{name}"),
        Err(why) => println!("error: {why}"),
    }
    drop(user);
}
