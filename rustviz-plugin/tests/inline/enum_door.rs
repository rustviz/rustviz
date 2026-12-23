#[derive(Debug)]
enum Door {
    Open,
    Closed,
    Locked { code: u32 },
}

impl Door {
    fn unlock(self, attempt: u32) -> Door {
        match self {
            Door::Locked { code } => {
                if code == attempt {
                    Door::Closed
                } else {
                    println!("Wrong code");
                    Door::Locked { code }
                }
            }
            other => other,
        }
    }
}

fn main() {
    let door = Door::Locked { code: 1234 };
    let door = door.unlock(1111);
    let mut door = door.unlock(1234);
    println!("{:?}", door);

    if let Door::Closed = door {
        door = Door::Open;
    }
    println!("{:?}", door);
}
