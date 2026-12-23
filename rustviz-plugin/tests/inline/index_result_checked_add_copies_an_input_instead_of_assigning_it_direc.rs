fn f(nums:&mut Vec<i32>){
        for i in 1..nums.len() {
            nums[i]+=nums[i-1];
        }
    }
