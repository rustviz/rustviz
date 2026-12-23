fn look(_: &(String, String), _: &mut (String, String)) {}
fn main() {
    look(&(String::new(), String::new()), &mut (String::new(), String::new()));
}
