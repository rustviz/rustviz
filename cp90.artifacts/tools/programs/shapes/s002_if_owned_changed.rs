fn build_path(folder: &str, hidden: bool) -> String {
    let mut path = String::from("/home/");
    if hidden {
        path.push('.');
    }
    path.push_str(folder);
    path
}
