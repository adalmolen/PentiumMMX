//! The cached handlers of common instructions against the plain decoder:
//! random 32-bit instructions with random registers must give the same
//! registers, flags, memory and cycle count both ways.

use pcmmx::bus::Bus;
use pcmmx::cpu::*;

const CODE: u32 = 0x1000;
const DATA: u32 = 0x8000;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) as u32
    }
}

/// A processor in flat 32-bit protected mode.
fn machine() -> (Cpu, Bus) {
    let mut bus = Bus::new_flat();
    let mut cpu = Cpu::new();
    // flat 32-bit segments, set up the way a program does it
    let gdt: [u64; 3] = [0, 0x00CF_9B00_0000_FFFF, 0x00CF_9300_0000_FFFF];
    for (i, d) in gdt.iter().enumerate() {
        bus.ram[0x100 + i * 8..0x108 + i * 8].copy_from_slice(&d.to_le_bytes());
    }
    bus.ram[0x80..0x86].copy_from_slice(&[0x17, 0, 0, 1, 0, 0]);
    let start = [
        0x31, 0xC0, 0x8E, 0xD8, // xor ax,ax; mov ds,ax
        0x0F, 0x01, 0x16, 0x80, 0x00, // lgdt [80h]
        0x0F, 0x20, 0xC0, 0x0C, 0x01, 0x0F, 0x22, 0xC0, // cr0.PE = 1
        0xB0, 0x10, 0x8E, 0xD8, 0x8E, 0xC0, 0x8E, 0xD0, 0x8E, 0xE0, 0x8E, 0xE8, // data segments
        0x66, 0xEA, 0x00, 0x10, 0x00, 0x00, 0x08, 0x00, // jmp 8:1000h
    ];
    bus.ram[0x500..0x500 + start.len()].copy_from_slice(&start);
    cpu.seg[CS].sel = 0;
    cpu.seg[CS].base = 0;
    cpu.eip = 0x500;
    while cpu.eip != CODE {
        assert!(cpu.step(&mut bus) == Step::Ok);
    }
    (cpu, bus)
}

/// Put an instruction behind a NOP and execute the NOP.
fn prepare(cpu: &mut Cpu, bus: &mut Bus, code: &[u8], r: [u32; 8], flags: u32) {
    let at = CODE as usize;
    bus.ram[at] = 0x90;
    bus.ram[at + 1..at + 1 + code.len()].copy_from_slice(code);
    let mut x = Rng(42);
    for b in bus.ram[DATA as usize - 0x1000..DATA as usize + 0x1000].iter_mut() {
        *b = x.next() as u8;
    }
    cpu.eip = CODE;
    cpu.eflags = flags;
    cpu.cycles = 0;
    assert!(cpu.step(bus) == Step::Ok);
    cpu.r = r;
}

#[test]
fn cached_and_plain_agree() {
    let mut x = Rng(0x1234_5678_9ABC_DEF1);
    let mut compared = 0;
    let (mut a, mut ba) = machine();
    let (mut b, mut bb) = machine();
    for _ in 0..20000 {
        // one instruction: an opcode with random bytes behind it
        let mut code: Vec<u8> = (0..12).map(|_| x.next() as u8).collect();
        let at = match x.next() % 8 {
            0 => {
                code[0] = 0x66;
                1
            }
            1 => {
                code[0] = [0x26, 0x2E, 0x36, 0x3E, 0x64, 0x65][x.next() as usize % 6];
                1
            }
            _ => 0,
        };
        if x.next() % 4 == 0 {
            code[at] = 0x0F;
            code[at + 1] = [0x80, 0x90, 0xAF, 0xB6, 0xB7, 0xBE, 0xBF][x.next() as usize % 7] | if x.next() % 2 == 0 { 0 } else { (x.next() % 16) as u8 };
            if !matches!(code[at + 1], 0x80..=0x9F | 0xAF | 0xB6 | 0xB7 | 0xBE | 0xBF) {
                continue;
            }
        } else if matches!(code[at], 0x0F | 0x6C..=0x6F | 0xD8..=0xDF | 0xE4..=0xE7 | 0xEC..=0xF4 | 0x9A | 0x9B | 0xCA..=0xCF | 0xEA | 0xFA | 0xFB) {
            continue; // FPU, I/O, far transfers, interrupts
        }
        // registers that make most addresses land in the data
        let r: [u32; 8] = std::array::from_fn(|i| if i == ESP || x.next() % 2 == 0 { DATA + x.next() % 0x400 } else { x.next() % 256 });
        let flags = 2 | x.next() & 0x8D5;
        prepare(&mut a, &mut ba, &code, r, flags);
        prepare(&mut b, &mut bb, &code, r, flags);
        let sa = a.step(&mut ba);
        let sb = b.run_slice(&mut bb, 0);
        assert!(sa == sb, "{code:02X?}");
        assert_eq!((a.r, a.eip, a.eflags, a.cycles), (b.r, b.eip, b.eflags, b.cycles), "{code:02X?} {r:X?} {flags:X}");
        assert!(ba.ram[..0x1_0000] == bb.ram[..0x1_0000], "{code:02X?} {r:X?}");
        compared += 1;
        if sa != Step::Ok || a.seg.iter().any(|s| !matches!(s.sel, 8 | 0x10)) {
            // shut down, or other segments loaded: start afresh
            (a, ba) = machine();
            (b, bb) = machine();
        }
    }
    assert!(compared > 10000);
}
