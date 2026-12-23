struct Shop {
    names: Vec<String>,
    visits: u32,
}

fn find_long(shop: &mut Shop) -> usize {
    let names = &shop.names;
    let mut index = 0;
    let found = loop {
        if index == names.len() || names[index].len() > 5 {
            break index;
        }
        index += 1;
    };
    shop.visits += 1;
    found
}
