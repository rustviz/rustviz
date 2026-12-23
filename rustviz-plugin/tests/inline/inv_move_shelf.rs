#[derive(Debug)]
struct Crate {
    label: String,
    weight: u32,
}

fn main() {
    let mut warehouse = vec![
        Crate { label: String::from("glass"), weight: 40 },
        Crate { label: String::from("steel"), weight: 300 },
        Crate { label: String::from("paper"), weight: 25 },
    ];
    let mut truck = Vec::new();
    let mut load = 0;

    while let Some(next) = warehouse.pop() {
        if load + next.weight > 200 {
            println!("{} is too heavy", next.label);
            continue;
        }
        load += next.weight;
        truck.push(next);
    }

    println!("Truck carries {} kg: {:?}", load, truck);
    println!("Warehouse is empty: {}", warehouse.is_empty());
}
