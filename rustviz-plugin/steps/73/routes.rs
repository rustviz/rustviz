#![allow(unused)]

struct User {
    name: String,
    email: String,
}

struct Team {
    lead: User,
    title: String,
}

fn through(mut user: User) {
    let r = &mut user;
    let e = &mut r.email;
    println!("{}", r.name);
    e.push('!');
    let name = user.name;
}

fn two_steps(mut team: Team, new: String) {
    let lead = &mut team.lead;
    let mail = &mut lead.email;
    lead.name = new;
    let title = team.title;
    mail.push_str(".org");
}

fn saved(mut team: Team) {
    let mail = {
        let lead = &mut team.lead;
        &mut lead.email
    };
    mail.push('!');
}

fn replace_both(a: &mut String, b: &mut String) {
    *a = String::from("Marie");
    *b = String::from("marie@example.org");
}

fn separate(user: &mut User) {
    replace_both(&mut user.name, &mut (*user).email);
}

fn lost(user: &mut User, next: String) {
    let name = &user.name;
    let email = &mut user.email;
    user.name = next;
    email.push('!');
}
