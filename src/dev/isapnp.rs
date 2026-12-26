//! ISA Plug and Play for the sound card, so that an operating system finds
//! it by itself. The card has one configuration, the one it always uses:
//! the BIOS activates it at power-on.

const WRITE_ADDRESS: u16 = 0x279;
const WRITE_DATA: u16 = 0xA79;

/// "CTL0024", serial number 1, and its checksum.
const SERIAL_ID: [u8; 9] = serial_id([0x0E, 0x8C, 0x00, 0x24, 0x01, 0x00, 0x00, 0x00]);

const RESOURCES: &[u8] = &[
    0x0A, 0x10, 0x10, // Plug and Play version 1.0
    0x82, 13, 0, b'S', b'o', b'u', b'n', b'd', b' ', b'B', b'o', b'a', b'r', b'd', b' ', b' ', // name
    0x16, 0x0E, 0x8C, 0x00, 0x31, 0x01, 0x00, // logical device CTL0031
    0x1C, 0x41, 0xD0, 0xB0, 0x03, // compatible with PNPB003
    0x22, 0x20, 0x00, // IRQ 5
    0x2A, 0x02, 0x08, // DMA 1, bytes
    0x2A, 0x20, 0x12, // DMA 5, words
    0x47, 0x01, 0x20, 0x02, 0x20, 0x02, 0x20, 0x10, // 220h-22Fh
    0x47, 0x01, 0x30, 0x03, 0x30, 0x03, 0x10, 0x02, // 330h-331h
    0x47, 0x01, 0x88, 0x03, 0x88, 0x03, 0x08, 0x04, // 388h-38Bh
    0x79, // end; the checksum follows
];

/// One step of the generator behind the initiation key and the checksum.
const fn lfsr(v: u8, bit: u8) -> u8 {
    v >> 1 | ((v ^ v >> 1 ^ bit) & 1) << 7
}

const fn serial_id(id: [u8; 8]) -> [u8; 9] {
    let mut r = [0; 9];
    let mut sum = 0x6A;
    let mut i = 0;
    while i < 64 {
        r[i / 8] = id[i / 8];
        sum = lfsr(sum, id[i / 8] >> (i % 8));
        i += 1;
    }
    r[8] = sum;
    r
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    WaitForKey,
    Sleep,
    Isolation,
    Config,
}

pub struct IsaPnp {
    state: State,
    /// progress in the initiation key
    key: u8,
    key_pos: u8,
    address: u8,
    read_port: u16,
    csn: u8,
    /// serial isolation: reads done (two for each of the 72 bits)
    bit: usize,
    /// position in the resource data, serial identifier first
    data: usize,
    device: u8,
    /// configuration registers of the logical device, 30h-7Fh
    reg: [u8; 0x50],
}

impl Default for IsaPnp {
    fn default() -> Self {
        Self::new()
    }
}

impl IsaPnp {
    pub fn new() -> IsaPnp {
        let mut p = IsaPnp { state: State::WaitForKey, key: 0x6A, key_pos: 0, address: 0, read_port: 0, csn: 0, bit: 0, data: 0, device: 0, reg: [0; 0x50] };
        p.configure();
        p
    }

    fn configure(&mut self) {
        self.reg = [0; 0x50];
        self.reg[0x00] = 1; // active
        for (at, v) in [(0x30, 0x02), (0x31, 0x20), (0x32, 0x03), (0x33, 0x30), (0x34, 0x03), (0x35, 0x88), (0x40, 5), (0x41, 2), (0x44, 1), (0x45, 5)] {
            self.reg[at] = v;
        }
    }

    /// Whether the card answers a read of this port.
    pub fn decodes(&self, port: u16) -> bool {
        port == self.read_port && matches!(self.state, State::Isolation | State::Config)
    }

    pub fn write(&mut self, port: u16, v: u8) -> bool {
        match port {
            WRITE_ADDRESS if self.state == State::WaitForKey => {
                if v == self.key {
                    self.key = lfsr(v, 0);
                    self.key_pos += 1;
                    if self.key_pos == 32 {
                        self.state = State::Sleep;
                    }
                } else {
                    self.key_pos = (v == 0x6A) as u8;
                    self.key = if v == 0x6A { lfsr(v, 0) } else { 0x6A };
                }
            }
            WRITE_ADDRESS => {
                self.address = v;
                if v == 1 {
                    self.bit = 0;
                }
            }
            WRITE_DATA => self.write_register(v),
            _ => return false,
        }
        true
    }

    fn write_register(&mut self, v: u8) {
        match self.address {
            _ if self.state == State::WaitForKey => {}
            0x00 if self.state == State::Isolation => self.read_port = (v as u16) << 2 | 3,
            0x02 => {
                if v & 1 != 0 {
                    self.configure();
                }
                if v & 4 != 0 {
                    self.csn = 0;
                }
                if v & 2 != 0 {
                    self.state = State::WaitForKey;
                    self.key = 0x6A;
                    self.key_pos = 0;
                }
            }
            0x03 => {
                self.data = 0;
                self.state = match v {
                    _ if v != self.csn => State::Sleep,
                    0 => State::Isolation,
                    _ => State::Config,
                };
            }
            0x06 if self.state != State::Sleep => {
                if self.state == State::Isolation {
                    // the serial identifier has just been read bit by bit
                    self.data = SERIAL_ID.len();
                }
                self.csn = v;
                self.state = State::Config;
            }
            0x07 if self.state == State::Config => self.device = v,
            r @ 0x30..=0x7F if self.state == State::Config && self.device == 0 => self.reg[r as usize - 0x30] = v,
            _ => {}
        }
    }

    pub fn read(&mut self) -> u8 {
        match self.address {
            0x01 if self.state == State::Isolation => {
                let i = self.bit;
                self.bit += 1;
                let set = i < 144 && SERIAL_ID[i / 16] & 1 << (i / 2 % 8) != 0;
                match (set, i % 2) {
                    (true, 0) => 0x55,
                    (true, _) => 0xAA,
                    _ => 0xFF,
                }
            }
            _ if self.state != State::Config => 0xFF,
            0x04 => {
                let i = self.data;
                self.data += 1;
                let n = SERIAL_ID.len();
                match i.checked_sub(n) {
                    None => SERIAL_ID[i],
                    Some(k) if k < RESOURCES.len() => RESOURCES[k],
                    Some(k) if k == RESOURCES.len() => RESOURCES.iter().fold(0u8, |s, &b| s.wrapping_sub(b)),
                    _ => 0xFF,
                }
            }
            0x05 => 1, // the next resource byte is ready
            0x06 => self.csn,
            0x07 => self.device,
            r @ 0x30..=0x7F if self.device == 0 => self.reg[r as usize - 0x30],
            _ => 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn isolate_and_read() {
        let mut p = IsaPnp::new();
        p.write(WRITE_ADDRESS, 0);
        p.write(WRITE_ADDRESS, 0);
        let mut k = 0x6A;
        for _ in 0..32 {
            p.write(WRITE_ADDRESS, k);
            k = lfsr(k, 0);
        }
        let reg = |p: &mut IsaPnp, r: u8, v: u8| {
            p.write(WRITE_ADDRESS, r);
            p.write(WRITE_DATA, v);
        };
        reg(&mut p, 3, 0);
        reg(&mut p, 0, 0x80);
        assert!(p.decodes(0x203));
        p.write(WRITE_ADDRESS, 1);
        let mut id = [0u8; 9];
        let mut sum = 0x6A;
        for i in 0..72 {
            let one = (p.read(), p.read()) == (0x55, 0xAA);
            id[i / 8] |= (one as u8) << (i % 8);
            if i < 64 {
                sum = lfsr(sum, one as u8);
            }
        }
        assert_eq!((id[..4].to_vec(), id[8]), (vec![0x0E, 0x8C, 0x00, 0x24], sum));
        reg(&mut p, 6, 1);
        reg(&mut p, 3, 1);
        p.write(WRITE_ADDRESS, 4);
        let all: Vec<u8> = (0..9 + RESOURCES.len() + 1).map(|_| p.read()).collect();
        assert_eq!(all[9..].iter().fold(0u8, |s, &b| s.wrapping_add(b)), 0);
        p.write(WRITE_ADDRESS, 0x70);
        assert_eq!(p.read(), 5);
    }
}
