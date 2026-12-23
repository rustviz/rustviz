struct User {
    id: u32,
    name: String,
}

fn find_user(users: &[User], id: u32) -> Option<&User> {
    for user in users {
        if user.id == id {
            return Some(user);
        }
    }
    None
}

fn main() {
    let users = vec![
        User { id: 1, name: String::from("Priya") },
        User { id: 2, name: String::from("Tom") },
    ];

    match find_user(&users, 2) {
        Some(user) => println!("Found {}", user.name),
        None => println!("No user with that id"),
    }

    let missing = find_user(&users, 7);
    println!("User 7 exists: {}", missing.is_some());
}
