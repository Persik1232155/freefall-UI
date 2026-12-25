#[derive(Default)]
pub struct VtFilter {
    state: u8,
}

impl VtFilter {
    pub fn clean(&mut self, input: &[u8]) -> Vec<u8> {
        let mut output = Vec::with_capacity(input.len());
        for &byte in input {
            match self.state {
                0 => if byte == 0x1b { self.state = 1; } else if byte != 7 { output.push(byte); },
                1 => match byte {
                    b'[' => self.state = 2,
                    b']' | b'P' | b'^' | b'_' => self.state = 3,
                    0x20..=0x2f => self.state = 5,
                    _ => self.state = 0,
                },
                2 => if (0x40..=0x7e).contains(&byte) { self.state = 0; } else if byte == 0x1b { self.state = 1; },
                3 => if byte == 7 { self.state = 0; } else if byte == 0x1b { self.state = 4; },
                4 => if byte == b'\\' { self.state = 0; } else if byte != 0x1b { self.state = 3; },
                5 => if (0x30..=0x7e).contains(&byte) { self.state = 0; },
                _ => self.state = 0,
            }
        }
        output
    }
}
