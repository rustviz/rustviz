fn pair(x: &mut (String, Box<String>)) -> &mut (String, Box<String>) { x }
fn f(c: &mut (String, Box<String>)) {
    pair(c).1 = Box::new(String::new());
}
