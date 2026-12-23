fn find_or_first<'a>(names: &'a mut [String], wanted: &str) -> &'a mut String {
    for index in 0..names.len() {
        if names[index] == wanted {
            return &mut names[index];
        }
    }
    println!("{wanted} not found");
    &mut names[0]
}
