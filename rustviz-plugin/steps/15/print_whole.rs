#![allow(unused)]

fn tuple(p: (u8,)) {
    println!("{:?}", p);
}

fn queue(mut bag: Vec<String>) -> Vec<String> {
    let view = &bag;
    println!("{view:?}");
    bag
}

fn mail(title: String) -> Option<Box<String>> {
    let note = Some(Box::new(title));
    println!("{note:?}");
    note
}

fn reuse(mut bag: Vec<String>) -> String {
    let earlier = format!("{bag:?}");
    bag = vec![];
    println!("{bag:?}");
    earlier
}

fn describe(pair: (bool, u8), name: Box<String>) -> String {
    format!("{pair:?} for {name}")
}
