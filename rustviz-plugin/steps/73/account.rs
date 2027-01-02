#![allow(unused)]

struct User {
    name: String,
    email: String,
    count: u32,
}

impl User {
    fn rename(&mut self, name: String) {
        self.name = name;
    }

    fn visit(&mut self) {
        self.count += 1;
    }

    fn announce(&self) {
        println!("{} has visited {} times", self.name, self.count);
    }

    fn edit(&mut self) {
        let e = &mut self.email;
        println!("{}", self.name);
        e.push('!');
        self.email.push_str(".org");
    }

    fn into_name(self) -> String {
        self.name
    }
}

fn change(mut user: User, name: String) {
    user.rename(name);
    user.visit();
    user.announce();
}
