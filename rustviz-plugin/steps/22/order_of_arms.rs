#![allow(unused)]
enum Action { Left, Right, Neither }
fn take(s: String) {}
fn finish(a: Action) {}

fn choose(a: Action, x: String, y: String) {
    match a {
        Action::Right => take(y),
        Action::Neither => (),
        Action::Left => take(x),
    }
    finish(a);
}
