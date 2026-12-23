static TABLE: [[i32; 3]; 2] = [[1,2,3],[4,5,6]];
        pub fn element() -> &'static i32 { &TABLE[0][1] }
        pub fn changing(mut i: usize) -> &'static i32 { i += 1; &TABLE[i][1] }
        pub fn static_value() -> i32 { TABLE[1][0] }
        pub fn whole() -> &'static [[i32; 3]; 2] { &TABLE }
