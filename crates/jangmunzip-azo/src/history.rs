//! Move-to-front recent-value history, ported from xunazo
//! `XAzoHistory.cpp/.h`. Original: Copyright(C) 2018 Bandisoft.
//! See lib.rs for the full xunazo zlib-license notice.
//! Altered source version (Rust port).

pub struct History {
    pub data: Vec<u32>,
}

impl History {
    pub fn new(size: usize) -> Self {
        History {
            data: vec![0; size],
        }
    }

    /// Return `data[index]` and move it to the front
    /// (original `GetDataAndUpdate`).
    pub fn get_and_update(&mut self, index: usize) -> u32 {
        let ret = self.data[index];
        self.data.copy_within(0..index, 1);
        self.data[0] = ret;
        ret
    }

    /// Push a value to the front, dropping the oldest
    /// (original `AddRecent`).
    pub fn add_recent(&mut self, value: u32) {
        let n = self.data.len();
        self.data.copy_within(0..n - 1, 1);
        self.data[0] = value;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn move_to_front() {
        let mut h = History::new(4);
        h.data = vec![10, 20, 30, 40];
        assert_eq!(h.get_and_update(2), 30);
        assert_eq!(h.data, vec![30, 10, 20, 40]);
        h.add_recent(99);
        assert_eq!(h.data, vec![99, 30, 10, 20]);
        assert_eq!(h.get_and_update(0), 99);
        assert_eq!(h.data, vec![99, 30, 10, 20]);
    }
}
