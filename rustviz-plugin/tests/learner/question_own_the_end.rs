// Fixed error[E0716]: temporary value dropped while borrowed
fn extension(path: &str) -> Option<String> {
    let ending = path.to_lowercase().rsplit('.').next()?.to_string();
    if ending.len() > 4 {
        return None;
    }
    Some(ending)
}

fn main() {
    for path in ["Photo.JPG", "notes", "a.md"] {
        if let Some(ending) = extension(path) {
            println!("{path}: {ending}");
        } else {
            println!("{path}: none");
        }
    }
}
