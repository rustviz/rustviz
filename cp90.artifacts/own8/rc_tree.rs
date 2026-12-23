use std::cell::RefCell;
use std::rc::Rc;

struct Member {
    name: String,
    friends: RefCell<Vec<Rc<Member>>>,
}

fn befriend(a: &Rc<Member>, b: &Rc<Member>) {
    a.friends.borrow_mut().push(Rc::clone(b));
}

fn main() {
    let ann = Rc::new(Member { name: "Ann".to_string(), friends: RefCell::new(vec![]) });
    let bo = Rc::new(Member { name: "Bo".to_string(), friends: RefCell::new(vec![]) });
    befriend(&ann, &bo);
    let count = Rc::strong_count(&bo);
    println!("{} has {} friend(s), {}", ann.name, ann.friends.borrow().len(), count);
    drop(bo);
    let friends = ann.friends.borrow();
    for friend in friends.iter() {
        println!("{}", friend.name);
    }
}
