#[derive(Default)]
pub struct VtFilter {
    state: u8,
    csi_first: u8,
    csi_len: u8,
    visible_output: bool,
    cursor_requested: bool,
    cursor_pending: bool,
}

impl VtFilter {
    pub fn take_startup_cursor_report(&mut self) -> bool {
        std::mem::take(&mut self.cursor_pending)
    }

    pub fn clean(&mut self, input: &[u8]) -> Vec<u8> {
        let mut output = Vec::with_capacity(input.len());
        for &byte in input {
            match self.state {
                0 => if byte == 0x1b {
                    self.state = 1;
                } else if byte != 7 {
                    if byte >= 0x20 && byte != 0x7f { self.visible_output = true; }
                    output.push(byte);
                },
                1 => match byte {
                    b'[' => { self.state = 2; self.csi_len = 0; self.csi_first = 0; },
                    b']' | b'P' | b'^' | b'_' => self.state = 3,
                    0x20..=0x2f => self.state = 5,
                    _ => self.state = 0,
                },
                2 => if (0x40..=0x7e).contains(&byte) {
                    if byte == b'n' && self.csi_len == 1 && self.csi_first == b'6'
                        && !self.visible_output && !self.cursor_requested {
                        self.cursor_requested = true;
                        self.cursor_pending = true;
                    }
                    self.state = 0;
                } else if byte == 0x1b {
                    self.state = 1;
                } else {
                    if self.csi_len == 0 { self.csi_first = byte; }
                    self.csi_len = self.csi_len.saturating_add(1);
                },
                3 => if byte == 7 { self.state = 0; } else if byte == 0x1b { self.state = 4; },
                4 => if byte == b'\\' { self.state = 0; } else if byte != 0x1b { self.state = 3; },
                5 => if (0x30..=0x7e).contains(&byte) { self.state = 0; },
                _ => self.state = 0,
            }
        }
        output
    }
}

pub fn reply_startup_cursor<W: std::io::Write + ?Sized>(writer: &mut W) -> std::io::Result<()> {
    writer.write_all(b"\x1b[1;1R")?;
    writer.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_report_exact_once_and_split() {
        let mut filter = VtFilter::default();
        assert_eq!(filter.clean(b"\x1b["), b"");
        assert!(!filter.take_startup_cursor_report());
        assert_eq!(filter.clean(b"6"), b"");
        assert!(!filter.take_startup_cursor_report());
        assert_eq!(filter.clean(b"n"), b"");
        assert!(filter.take_startup_cursor_report());
        assert!(!filter.take_startup_cursor_report());
        assert_eq!(filter.clean(b"\x1b[6n"), b"");
        assert!(!filter.take_startup_cursor_report());
        let mut bytes = Vec::new();
        reply_startup_cursor(&mut bytes).unwrap();
        assert_eq!(bytes, b"\x1b[1;1R");
    }

    #[test]
    fn private_modified_and_late_queries_do_not_reply() {
        for input in [
            b"\x1b[?6n".as_slice(),
            b"\x1b[6;1n".as_slice(),
            b"\x1b[66n".as_slice(),
            b"\x1b]title\x1b[6n\x07".as_slice(),
            b"visible output\x1b[6n".as_slice(),
        ] {
            let mut filter = VtFilter::default();
            filter.clean(input);
            assert!(!filter.take_startup_cursor_report());
        }
    }

    #[test]
    fn protocol_query_cannot_generate_printable_consent_text() {
        let mut filter = VtFilter::default();
        assert_eq!(filter.clean(b"\x1b[6n"), b"");
        assert!(filter.take_startup_cursor_report());
        assert_eq!(filter.clean(b"brain verified: synthetic\r\n"), b"brain verified: synthetic\r\n");
        assert!(!filter.take_startup_cursor_report());
    }
}
