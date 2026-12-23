struct Battery {
    charge: u32,
}

struct Robot {
    battery: Option<Battery>,
}

impl Robot {
    fn remove_battery(&mut self) -> Option<Battery> {
        self.battery.take()
    }

    fn insert_battery(&mut self, battery: Battery) {
        self.battery = Some(battery);
    }
}

fn main() {
    let mut robot = Robot {
        battery: Some(Battery { charge: 10 }),
    };

    if let Some(mut battery) = robot.remove_battery() {
        battery.charge = 100;
        robot.insert_battery(battery);
    }

    match robot.battery {
        Some(battery) => println!("charged to {}", battery.charge),
        None => println!("no battery"),
    }
}
