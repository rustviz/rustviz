fn login(user: String, attempts: u32) -> String {
    if attempts > 3 && user != "admin" {
        return String::from("locked");
    }
    user
}
