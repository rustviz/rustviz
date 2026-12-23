struct Member {
    name: String,
    age: u32,
}

fn oldest(members: &[Member]) -> Option<&Member> {
    let mut best = members.first()?;
    for member in members {
        if member.age > best.age {
            best = member;
        }
    }
    Some(best)
}

fn main() {
    let members = vec![
        Member { name: String::from("Ines"), age: 34 },
        Member { name: String::from("Tom"), age: 51 },
        Member { name: String::from("Yuki"), age: 27 },
    ];

    let found = oldest(&members);
    println!("There are {} members", members.len());
    match found {
        Some(member) => println!("{} is the oldest, at {}", member.name, member.age),
        None => println!("The club is empty"),
    }
}
