struct Pair { name: String, count: i32 }
fn pair() -> Pair { Pair { name: String::from("field"), count: 4 } }
fn optional() -> Option<String> { Some(String::from("payload")) }
fn tuple() -> (String, i32) { (String::from("tuple"), 5) }
fn main() {
    let v = vec![1, 2, 3];
    if let [x, rest @ ..] = v.as_slice() {
        println!("full={} tail={} x={} same={}", v.len(), rest.len(), x, std::ptr::eq(v.as_slice(), rest));
    }
    let (_, name) = (0, pair().name);
    let count = pair().count;
    if let Some(payload) = optional() { println!("{}", payload); }
    let (text, number) = tuple();
    println!("{} {} {} {}", name, count, text, number);
}

fn return_field() -> String { pair().name }
fn consume(_: i32) {}
fn pass_field() { consume(pair().count); }
