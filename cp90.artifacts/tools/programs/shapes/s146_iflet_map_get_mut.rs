use std::collections::HashMap;

fn buy(stock: &mut HashMap<String, u32>, item: &str) -> bool {
    if let Some(count) = stock.get_mut(item) {
        if *count > 0 {
            *count -= 1;
            return true;
        }
    }
    println!("{item} is sold out");
    stock.remove(item);
    false
}
