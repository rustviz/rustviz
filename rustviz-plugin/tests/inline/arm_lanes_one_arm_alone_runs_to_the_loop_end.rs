enum List {
    Cons(String, Box<List>),
    Nil,
}

fn find_long(mut list: List) -> Option<String> {
    'search: loop {
        let sentinel = String::from("scan");
        match list {
            List::Cons(head, tail) => {
                if head.len() > 3 {
                    break 'search Some(head);
                }
                let _ = sentinel.len();
                list = *tail;
            }
            List::Nil => break 'search None,
        }
    }
}

fn main() {
    let l = List::Cons(String::from("hello"), Box::new(List::Nil));
    let _ = find_long(l);
}
