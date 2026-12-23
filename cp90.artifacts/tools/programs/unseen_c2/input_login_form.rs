struct Login {
    user: String,
    password: String,
}

fn check_user(user: &str) -> Result<String, String> {
    if user.len() < 3 {
        Err(format!("User name '{}' is too short", user))
    } else {
        Ok(user.to_string())
    }
}

fn read_login(line: &str) -> Result<Login, String> {
    let parts: Vec<&str> = line.split(' ').collect();
    if parts.len() != 2 {
        return Err("Expected a name and a password".to_string());
    }
    let user = check_user(parts[0])?;
    let password = parts[1].to_string();
    Ok(Login { user, password })
}

fn main() {
    let result = read_login("maria secret123");
    match result {
        Ok(login) => {
            println!("Welcome, {}", login.user);
            println!("Password has {} characters", login.password.len());
        }
        Err(e) => eprintln!("Login failed: {}", e),
    }
}
