fn first<'a>(pair: &'a (String, String), _: &(String, String)) -> &'a String { &pair.0 }
fn look(_: &String) {}
fn main() {
    look(first(&(String::new(), String::new()), &(String::new(), String::new())));
}
