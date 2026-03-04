use std::collections::VecDeque;
use std::io::Write;
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct LogBuffer {
    data: Arc<Mutex<VecDeque<u8>>>,
    capacity: usize,
}

impl LogBuffer {
    pub fn new(capacity: usize) -> Self {
        Self {
            data: Arc::new(Mutex::new(VecDeque::with_capacity(capacity))),
            capacity,
        }
    }

    pub fn get_flat_data(&self) -> Vec<u8> {
        let guard = self.data.lock().unwrap();
        let (slice1, slice2) = guard.as_slices();
        [slice1, slice2].concat()
    }
}

impl Write for LogBuffer {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let mut guard = self.data.lock().unwrap();

        let to_write = if buf.len() > self.capacity {
            &buf[buf.len() - self.capacity..]
        } else {
            buf
        };

        let overflow = (guard.len() + to_write.len()).saturating_sub(self.capacity);
        if overflow > 0 {
            guard.drain(0..overflow);
        }

        guard.extend(to_write);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
