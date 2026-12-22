struct Person {
    name: String,
    age: u32,
}

fn main() {
    let mut people = vec![
        Person { name: String::from("Ana"), age: 31 },
        Person { name: String::from("Bo"), age: 58 },
    ];
    let retired = 65;
    let Some(oldest) = people.iter().max_by_key(|person| person.age) else {
        println!("nobody here");
        return;
    };
    println!("{} works {} more years", oldest.name, retired - oldest.age);
    people.retain(|person| person.age < 50);
    println!("{} left", people.len());
}
