struct Form {
    age: Option<u32>,
}
fn main() {
    let form = Form { age: Some(30) };
    println!("{:?}", form.age);
}
