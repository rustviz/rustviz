struct Table {
    rows: Vec<Vec<i32>>,
}

impl Table {
    fn set(&mut self, r: usize, c: usize, value: i32) -> Option<()> {
        let row = self.rows.get(r)?;
        if c >= row.len() {
            return None;
        }
        self.rows[r][c] = value;
        Some(())
    }
    fn first(&self) -> Option<i32> {
        self.rows.first()?.first().copied()
    }
}

#[derive(Clone, Copy)]
enum Direction {
    Up,
    Down,
}

fn change(floor: i32, direction: Direction) -> Result<i32, String> {
    match direction {
        Direction::Up if floor < 3 => Ok(floor + 1),
        Direction::Down if floor > 0 => Ok(floor - 1),
        _ => Err(format!("floor {floor} is the last")),
    }
}

fn walk(mut floor: i32, steps: &[Direction]) -> Result<i32, String> {
    floor = change(floor, Direction::Up)?;
    for step in steps {
        floor = change(floor, *step)?;
    }
    for step in steps.iter().copied() {
        floor = change(floor, step)?;
    }
    Ok(floor)
}

fn longest(text: &str) -> usize {
    let mut most = 0;
    for line in text.lines() {
        most = most.max(line.len());
    }
    most
}

fn main() {
    let mut table = Table { rows: vec![vec![1, 2]] };
    table.set(0, 1, 5);
    println!("{:?} {:?} {}", table.first(), walk(1, &[Direction::Down]).ok(), longest("a\nbb"));
}
