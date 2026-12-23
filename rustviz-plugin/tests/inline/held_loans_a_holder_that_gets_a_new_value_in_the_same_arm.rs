struct Tag {
    size: u32,
}

fn main() {
    let mut left = Tag { size: 1 };
    let right = Tag { size: 2 };
    let mut label = &left;
    if right.size > 1 {
        left.size = 5;
        label = &right;
    }
    println!("{}", label.size);
}
