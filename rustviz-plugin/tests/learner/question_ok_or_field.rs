struct User {
    email: Option<String>,
}

fn email_of(user: User) -> Result<String, String> {
    let email = user.email.ok_or(String::from("no email"))?;
    if email.is_empty() {
        return Err(String::from("blank email"));
    }
    Ok(email)
}

fn main() {
    println!("{:?}", email_of(User { email: None }));
}
