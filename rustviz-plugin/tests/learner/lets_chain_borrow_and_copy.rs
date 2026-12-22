struct Form {
    name: Option<String>,
    age: Option<u32>,
}
fn main() {
    let form = Form { name: Some(String::from("Mia")), age: Some(30) };
    if let Some(name) = &form.name
        && let Some(age) = form.age
        && age >= 18
    {
        println!("{name} may enter");
    } else {
        println!("sorry");
    }
    let name = form.name.unwrap_or_default();
    println!("{name}");
}
