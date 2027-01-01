#![allow(unused)]

struct User { name: String, age: u32 }

fn assign(mut user: User, next: User, value: String) {
    user.name = {
        user = next;
        value
    };
}

fn update(mut user: User, next: User) {
    user.age += {
        user = next;
        2
    };
}

fn pointer(user: &mut User) {
    user.age = 1;
}

fn adjacent(mut user: User) {
    user.age += 1;
}
