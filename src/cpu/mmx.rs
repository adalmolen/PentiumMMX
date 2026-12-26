//! The MMX instructions. The eight 64-bit registers share the storage of
//! the FPU registers: MM0-MM7 are the significands of the physical registers.

use super::f80::F80;
use super::*;

/// Apply `f` to the packed elements of two operands (`N` bits each).
#[inline(always)]
fn lanes<const N: u32>(a: u64, b: u64, f: impl Fn(u64, u64) -> u64) -> u64 {
    let m = (1u64 << N) - 1;
    let mut r = 0;
    let mut sh = 0;
    while sh < 64 {
        r |= (f((a >> sh) & m, (b >> sh) & m) & m) << sh;
        sh += N;
    }
    r
}

fn bytes(a: u64, b: u64, f: impl Fn(u8, u8) -> u8) -> u64 {
    lanes::<8>(a, b, |x, y| f(x as u8, y as u8) as u64)
}
fn words(a: u64, b: u64, f: impl Fn(u16, u16) -> u16) -> u64 {
    lanes::<16>(a, b, |x, y| f(x as u16, y as u16) as u64)
}
fn dwords(a: u64, b: u64, f: impl Fn(u32, u32) -> u32) -> u64 {
    lanes::<32>(a, b, |x, y| f(x as u32, y as u32) as u64)
}

/// PACK: narrow the elements of `a` (low half of the result) and `b`.
fn pack(a: u64, b: u64, from: u32, f: impl Fn(i32) -> u64) -> u64 {
    let to = from / 2;
    let mut r = 0u64;
    for (k, v) in [a, b].into_iter().enumerate() {
        for i in 0..64 / from {
            let x = ((v >> (i * from)) << (64 - from)) as i64 >> (64 - from);
            r |= (f(x as i32) & ((1 << to) - 1)) << (k as u32 * 32 + i * to);
        }
    }
    r
}

/// PUNPCK: interleave the low (or high) halves of `a` and `b`.
fn unpack(a: u64, b: u64, bits: u32, high: bool) -> u64 {
    let (a, b) = if high { (a >> 32, b >> 32) } else { (a, b) };
    let m = (1u64 << bits) - 1;
    let mut r = 0;
    for i in 0..32 / bits {
        r |= ((a >> (i * bits)) & m) << (2 * i * bits);
        r |= ((b >> (i * bits)) & m) << ((2 * i + 1) * bits);
    }
    r
}

/// Shift by a 64-bit count. `kind`: 0 = right logical, 1 = right
/// arithmetic, 2 = left; `bits` is the element size.
fn shift(a: u64, count: u64, kind: u8, bits: u32) -> u64 {
    if count >= bits as u64 && kind != 1 {
        return 0;
    }
    let c = count.min(bits as u64 - 1) as u32;
    if bits == 64 {
        return if kind == 2 { a << c } else { a >> c };
    }
    let one = |x: u64| match kind {
        0 => x >> c,
        1 => (((x << (64 - bits)) as i64) >> (64 - bits + c)) as u64,
        _ => x << c,
    };
    if bits == 16 { lanes::<16>(a, 0, |x, _| one(x)) } else { lanes::<32>(a, 0, |x, _| one(x)) }
}

/// The operations with two 64-bit operands, by second opcode byte.
fn binary(op: u8, a: u64, b: u64) -> Option<u64> {
    let eq = |c: bool| if c { u64::MAX } else { 0 };
    Some(match op {
        0x60 => unpack(a, b, 8, false),
        0x61 => unpack(a, b, 16, false),
        0x62 => unpack(a, b, 32, false),
        0x63 => pack(a, b, 16, |x| x.clamp(-128, 127) as u64),
        0x64 => lanes::<8>(a, b, |x, y| eq(x as i8 > y as i8)),
        0x65 => lanes::<16>(a, b, |x, y| eq(x as i16 > y as i16)),
        0x66 => lanes::<32>(a, b, |x, y| eq(x as i32 > y as i32)),
        0x67 => pack(a, b, 16, |x| x.clamp(0, 255) as u64),
        0x68 => unpack(a, b, 8, true),
        0x69 => unpack(a, b, 16, true),
        0x6A => unpack(a, b, 32, true),
        0x6B => pack(a, b, 32, |x| x.clamp(-32768, 32767) as u64),
        0x74 => lanes::<8>(a, b, |x, y| eq(x == y)),
        0x75 => lanes::<16>(a, b, |x, y| eq(x == y)),
        0x76 => lanes::<32>(a, b, |x, y| eq(x == y)),
        0xD1 => shift(a, b, 0, 16),
        0xD2 => shift(a, b, 0, 32),
        0xD3 => shift(a, b, 0, 64),
        0xD5 => words(a, b, u16::wrapping_mul),
        0xD8 => bytes(a, b, u8::saturating_sub),
        0xD9 => words(a, b, u16::saturating_sub),
        0xDB => a & b,
        0xDC => bytes(a, b, u8::saturating_add),
        0xDD => words(a, b, u16::saturating_add),
        0xDF => !a & b,
        0xE1 => shift(a, b, 1, 16),
        0xE2 => shift(a, b, 1, 32),
        0xE5 => words(a, b, |x, y| ((x as i16 as i32 * y as i16 as i32) >> 16) as u16),
        0xE8 => bytes(a, b, |x, y| (x as i8).saturating_sub(y as i8) as u8),
        0xE9 => words(a, b, |x, y| (x as i16).saturating_sub(y as i16) as u16),
        0xEB => a | b,
        0xEC => bytes(a, b, |x, y| (x as i8).saturating_add(y as i8) as u8),
        0xED => words(a, b, |x, y| (x as i16).saturating_add(y as i16) as u16),
        0xEF => a ^ b,
        0xF1 => shift(a, b, 2, 16),
        0xF2 => shift(a, b, 2, 32),
        0xF3 => shift(a, b, 2, 64),
        0xF5 => dwords(a, b, |x, y| {
            let p = |s: u32| (x >> s) as i16 as i32 * ((y >> s) as i16 as i32);
            p(0).wrapping_add(p(16)) as u32
        }),
        0xF8 => bytes(a, b, u8::wrapping_sub),
        0xF9 => words(a, b, u16::wrapping_sub),
        0xFA => dwords(a, b, u32::wrapping_sub),
        0xFC => bytes(a, b, u8::wrapping_add),
        0xFD => words(a, b, u16::wrapping_add),
        0xFE => dwords(a, b, u32::wrapping_add),
        _ => return None,
    })
}

pub(crate) fn is_mmx(op: u8) -> bool {
    matches!(op, 0x60..=0x6B | 0x6E..=0x6F | 0x71..=0x77 | 0x7E..=0x7F | 0xD1..=0xD3 | 0xD5 | 0xD8 | 0xD9
        | 0xDB..=0xDD | 0xDF | 0xE1 | 0xE2 | 0xE5 | 0xE8 | 0xE9 | 0xEB..=0xED | 0xEF | 0xF1..=0xF3 | 0xF5
        | 0xF8..=0xFA | 0xFC..=0xFE)
}

impl Cpu {
    fn set_mm(&mut self, i: u8, v: u64) {
        self.fpu.regs[i as usize] = F80 { sign: true, exp: 0x7FFF, man: v };
    }

    /// 0F xx with `is_mmx(xx)`.
    pub(crate) fn mmx(&mut self, bus: &mut Bus, op: u8) -> R<()> {
        if self.cr0 & CR0_EM != 0 {
            return Err(ud());
        }
        if self.cr0 & CR0_TS != 0 {
            return Err(nm());
        }
        self.fpu_check_pending(bus)?;
        if op == 0x77 {
            self.fpu.tag = 0xFFFF; // EMMS
            return Ok(());
        }
        let ea = self.modrm(bus)?;
        let mm = |c: &Cpu, i: u8| c.fpu.regs[i as usize].man;
        // the result is stored after everything that can fault
        let result = match op {
            0x71..=0x73 => {
                let n = self.fetch8(bus)? as u64;
                let bits = 16 << (op - 0x71);
                let kind = match ea.reg {
                    2 => 0,
                    4 if bits != 64 => 1,
                    6 => 2,
                    _ => return Err(ud()),
                };
                if !ea.is_reg() {
                    return Err(ud());
                }
                Some((ea.rm, shift(mm(self, ea.rm), n, kind, bits)))
            }
            0x6E => Some((ea.reg, self.rm_read(bus, &ea, 4)? as u64)),
            0x7E => {
                let v = mm(self, ea.reg) as u32;
                self.rm_write(bus, &ea, 4, v)?;
                None
            }
            0x7F => {
                let v = mm(self, ea.reg);
                if ea.is_reg() {
                    Some((ea.rm, v))
                } else {
                    self.wr64(bus, ea.seg, ea.off, v)?;
                    None
                }
            }
            _ => {
                let b = if ea.is_reg() {
                    mm(self, ea.rm)
                } else if matches!(op, 0x60..=0x62) {
                    self.rd32(bus, ea.seg, ea.off)? as u64
                } else {
                    self.rd64(bus, ea.seg, ea.off)?
                };
                let r = if op == 0x6F { b } else { binary(op, mm(self, ea.reg), b).ok_or(ud())? };
                Some((ea.reg, r))
            }
        };
        self.fpu.top = 0;
        self.fpu.tag = 0;
        if let Some((i, v)) = result {
            self.set_mm(i, v);
        }
        Ok(())
    }

    pub(crate) fn rd64(&mut self, bus: &mut Bus, s: usize, off: u32) -> R<u64> {
        let lin = self.seg_check(s, off, 8, false)?;
        if !self.ac_risk(lin, 8) && let Some(i) = self.tlb_ram(lin, 8, false) {
            return Ok(u64::from_le_bytes(bus.ram[i..i + 8].try_into().unwrap()));
        }
        self.align_check(lin, 8)?;
        let lo = self.rd32(bus, s, off)? as u64;
        Ok(lo | (self.rd32(bus, s, off.wrapping_add(4))? as u64) << 32)
    }

    pub(crate) fn wr64(&mut self, bus: &mut Bus, s: usize, off: u32, v: u64) -> R<()> {
        let lin = self.seg_check(s, off, 8, true)?;
        if !self.ac_risk(lin, 8) && let Some(i) = self.tlb_ram(lin, 8, true) {
            bus.ram[i..i + 8].copy_from_slice(&v.to_le_bytes());
            return Ok(());
        }
        self.align_check(lin, 8)?;
        // both pages must be writable before anything is stored
        let u = self.cpl == 3;
        self.translate(bus, lin, true, u)?;
        self.translate(bus, lin.wrapping_add(7), true, u)?;
        self.wr32(bus, s, off, v as u32)?;
        self.wr32(bus, s, off.wrapping_add(4), (v >> 32) as u32)
    }
}
