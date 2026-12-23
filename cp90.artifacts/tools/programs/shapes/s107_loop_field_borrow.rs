struct Tank {
    levels: Vec<u32>,
    limit: usize,
}

fn fill(mut tank: Tank) -> Tank {
    let levels = &mut tank.levels;
    loop {
        levels.push(1);
        if levels.len() >= tank.limit {
            break;
        }
    }
    tank.limit = 0;
    tank
}
