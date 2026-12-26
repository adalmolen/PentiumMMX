//! Fast path for 32-bit code: a cache of decoded instructions.
//!
//! The common instructions are decoded once into a handler with ready
//! operands, found again by the physical address of their first byte. An
//! entry is used only while the bytes in memory are still those it was
//! made from, so self-modifying code and DMA need no bookkeeping. All other
//! instructions, 16-bit code and code near the end of a page go through
//! [`Cpu::step`]. Both ways give the same results, the cycle count included.

use super::exec::Ea;
use super::*;

const SIZE: usize = 1 << 14;
/// longest instruction that is cached; also the bytes compared
const LEN: usize = 8;
/// "no register" in an address
const NONE: u8 = 8;

type Handler = fn(&mut Cpu, &mut Bus, &Decoded) -> R<()>;

#[derive(Clone, Copy)]
pub(super) struct Decoded {
    bytes: u64,
    /// None: not handled here
    run: Option<Handler>,
    disp: u32,
    imm: u32,
    /// upper part of the physical address, plus 1 (0 = empty)
    tag: u16,
    len: u8,
    /// register field of the ModR/M byte, or the condition
    reg: u8,
    /// base register of the address, or the operand if it is a register
    base: u8,
    index: u8,
    scale: u8,
    seg: u8,
}

const EMPTY: Decoded = Decoded { bytes: 0, run: None, disp: 0, imm: 0, tag: 0, len: 1, reg: 0, base: NONE, index: NONE, scale: 0, seg: DS as u8 };

pub(super) type Cache = Vec<Decoded>;

pub(super) fn new_cache() -> Cache {
    vec![EMPTY; SIZE]
}

/// Reads the bytes of an instruction while it is decoded.
struct Bytes<'a> {
    code: &'a [u8],
    pos: usize,
}

impl Bytes<'_> {
    /// Past the end this gives zeros; the length is checked afterwards.
    fn u8(&mut self) -> u8 {
        let v = self.code.get(self.pos).copied().unwrap_or(0);
        self.pos += 1;
        v
    }
    fn s8(&mut self) -> u32 {
        self.u8() as i8 as i32 as u32
    }
    fn u16(&mut self) -> u32 {
        self.u8() as u32 | (self.u8() as u32) << 8
    }
    fn u32(&mut self) -> u32 {
        self.u16() | self.u16() << 16
    }
}

/// The handler `$f::<.., SZ, MEM>` for an operand size and a kind of operand.
macro_rules! pick {
    ($sz:expr, $mem:expr, $f:ident $(, $c:literal)*) => {
        match ($sz, $mem) {
            (1, false) => Cpu::$f::<$($c,)* 1, false> as Handler,
            (1, true) => Cpu::$f::<$($c,)* 1, true>,
            (2, false) => Cpu::$f::<$($c,)* 2, false>,
            (2, true) => Cpu::$f::<$($c,)* 2, true>,
            (_, false) => Cpu::$f::<$($c,)* 4, false>,
            (_, true) => Cpu::$f::<$($c,)* 4, true>,
        }
    };
}

macro_rules! pick_alu {
    ($op:expr, $sz:expr, $mem:expr, $f:ident) => {
        match $op {
            0 => pick!($sz, $mem, $f, 0),
            1 => pick!($sz, $mem, $f, 1),
            2 => pick!($sz, $mem, $f, 2),
            3 => pick!($sz, $mem, $f, 3),
            4 => pick!($sz, $mem, $f, 4),
            5 => pick!($sz, $mem, $f, 5),
            6 => pick!($sz, $mem, $f, 6),
            _ => pick!($sz, $mem, $f, 7),
        }
    };
}

/// Decode the ModR/M byte and what belongs to it; true for a memory operand.
fn modrm(d: &mut Decoded, b: &mut Bytes, seg: Option<usize>) -> bool {
    let m = b.u8();
    let md = m >> 6;
    d.reg = m >> 3 & 7;
    d.base = m & 7;
    if md == 3 {
        return false;
    }
    let mut no_base = md == 0 && d.base == 5;
    if d.base == 4 {
        let sib = b.u8();
        d.base = sib & 7;
        no_base = md == 0 && d.base == 5;
        d.index = sib >> 3 & 7;
        d.scale = sib >> 6;
        if d.index == 4 {
            // no index: the scale factor applies to the base register
            d.index = NONE;
            if d.scale > 0 && !no_base {
                d.index = d.base;
                d.base = NONE;
            }
        }
    }
    let based_on = if d.base == NONE { d.index } else { d.base } as usize;
    let default = if !no_base && (based_on == ESP || based_on == EBP) { SS } else { DS };
    d.seg = seg.unwrap_or(default) as u8;
    if no_base {
        d.base = NONE;
        d.disp = b.u32();
    }
    match md {
        1 => d.disp = b.s8(),
        2 => d.disp = b.u32(),
        _ => {}
    }
    true
}

/// Decode the instruction at the start of `code` (32-bit code segment).
fn decode(code: &[u8]) -> Decoded {
    let mut d = EMPTY;
    let mut b = Bytes { code, pos: 0 };
    let mut seg = None;
    let mut wide = 4u8;
    let op = loop {
        match b.u8() {
            0x26 => seg = Some(ES),
            0x2E => seg = Some(CS),
            0x36 => seg = Some(SS),
            0x3E => seg = Some(DS),
            0x64 => seg = Some(FS),
            0x65 => seg = Some(GS),
            0x66 => wide = 2,
            op => break op,
        }
        if b.pos > 4 {
            return EMPTY;
        }
    };
    let sz = if op & 1 == 0 { 1 } else { wide };
    let imm = |b: &mut Bytes, sz: u8| match sz {
        1 => b.u8() as u32,
        2 => b.u16(),
        _ => b.u32(),
    };
    let run: Option<Handler> = match op {
        0x00..=0x3F if op & 7 < 4 => {
            let mem = modrm(&mut d, &mut b, seg);
            Some(if op & 2 == 0 { pick_alu!(op >> 3, sz, mem, f_alu_rm_r) } else { pick_alu!(op >> 3, sz, mem, f_alu_r_rm) })
        }
        0x00..=0x3F if op & 7 < 6 => {
            d.imm = imm(&mut b, sz);
            d.base = EAX as u8;
            Some(pick_alu!(op >> 3, sz, false, f_alu_rm_i))
        }
        0x40..=0x4F => {
            d.base = op & 7;
            Some(if op & 8 == 0 { pick!(wide, false, f_inc) } else { pick!(wide, false, f_dec) })
        }
        0x50..=0x57 if wide == 4 => {
            d.base = op & 7;
            Some(Cpu::f_push::<false>)
        }
        0x58..=0x5F if wide == 4 => {
            d.base = op & 7;
            Some(Cpu::f_pop)
        }
        0x68 if wide == 4 => {
            d.imm = b.u32();
            Some(Cpu::f_push_i)
        }
        0x6A if wide == 4 => {
            d.imm = b.s8();
            Some(Cpu::f_push_i)
        }
        0x70..=0x7F if wide == 4 => {
            d.reg = op & 15;
            d.imm = b.s8();
            Some(jcc(op & 15))
        }
        0x80..=0x83 => {
            let mem = modrm(&mut d, &mut b, seg);
            d.imm = if op == 0x83 { b.s8() } else { imm(&mut b, sz) };
            Some(pick_alu!(d.reg, sz, mem, f_alu_rm_i))
        }
        0x84 | 0x85 => {
            let mem = modrm(&mut d, &mut b, seg);
            Some(pick!(sz, mem, f_test))
        }
        0x88 | 0x89 => {
            let mem = modrm(&mut d, &mut b, seg);
            Some(pick!(sz, mem, f_mov_rm_r))
        }
        0x8A | 0x8B => {
            let mem = modrm(&mut d, &mut b, seg);
            Some(pick!(sz, mem, f_mov_r_rm))
        }
        0x8D if wide == 4 => modrm(&mut d, &mut b, seg).then_some(Cpu::f_lea as Handler),
        0x90 => Some(Cpu::f_nop),
        0x99 if wide == 4 => Some(Cpu::f_cdq),
        0xA0..=0xA3 => {
            d.disp = b.u32();
            d.seg = seg.unwrap_or(DS) as u8;
            d.reg = EAX as u8;
            Some(if op & 2 == 0 { pick!(sz, true, f_load) } else { pick!(sz, true, f_mov_rm_r) })
        }
        0xA8 | 0xA9 => {
            d.imm = imm(&mut b, sz);
            d.base = EAX as u8;
            Some(pick!(sz, false, f_test_i))
        }
        0xB0..=0xB7 => {
            d.base = op & 7;
            d.imm = b.u8() as u32;
            Some(pick!(1, false, f_mov_rm_i))
        }
        0xB8..=0xBF => {
            d.base = op & 7;
            d.imm = imm(&mut b, wide);
            Some(pick!(wide, false, f_mov_rm_i))
        }
        0xC0 | 0xC1 | 0xD0 | 0xD1 => {
            let mem = modrm(&mut d, &mut b, seg);
            d.imm = if op < 0xD0 { b.u8() as u32 } else { 1 };
            Some(pick!(sz, mem, f_shift, false))
        }
        0xD2 | 0xD3 => {
            let mem = modrm(&mut d, &mut b, seg);
            Some(pick!(sz, mem, f_shift, true))
        }
        0xC3 if wide == 4 => Some(Cpu::f_ret),
        0xC2 if wide == 4 => {
            d.imm = b.u16();
            Some(Cpu::f_ret)
        }
        0xC6 | 0xC7 => {
            let mem = modrm(&mut d, &mut b, seg);
            d.imm = imm(&mut b, sz);
            (d.reg == 0).then(|| pick!(sz, mem, f_mov_rm_i))
        }
        0xC9 if wide == 4 => Some(Cpu::f_leave),
        0xE8 if wide == 4 => {
            d.imm = b.u32();
            Some(Cpu::f_call)
        }
        0xE9 if wide == 4 => {
            d.imm = b.u32();
            Some(Cpu::f_jmp)
        }
        0xEB if wide == 4 => {
            d.imm = b.s8();
            Some(Cpu::f_jmp)
        }
        0xF6 | 0xF7 => {
            let mem = modrm(&mut d, &mut b, seg);
            if d.reg < 2 {
                d.imm = imm(&mut b, sz);
                Some(pick!(sz, mem, f_test_i))
            } else {
                Some(pick!(sz, mem, f_group3))
            }
        }
        0xFE | 0xFF => {
            let mem = modrm(&mut d, &mut b, seg);
            match d.reg {
                0 => Some(pick!(sz, mem, f_inc)),
                1 => Some(pick!(sz, mem, f_dec)),
                2 if op == 0xFF && wide == 4 => Some(if mem { Cpu::f_call_rm::<true> } else { Cpu::f_call_rm::<false> }),
                4 if op == 0xFF && wide == 4 => Some(if mem { Cpu::f_jmp_rm::<true> } else { Cpu::f_jmp_rm::<false> }),
                6 if op == 0xFF && wide == 4 && mem => Some(Cpu::f_push::<true>),
                _ => None,
            }
        }
        0x0F => match b.u8() {
            op @ 0x80..=0x8F if wide == 4 => {
                d.imm = b.u32();
                d.reg = op & 15;
                Some(jcc(op & 15))
            }
            op @ 0x90..=0x9F => {
                let mem = modrm(&mut d, &mut b, seg);
                d.reg = op & 15;
                Some(if mem { Cpu::f_setcc::<true> } else { Cpu::f_setcc::<false> })
            }
            0xAF => {
                let mem = modrm(&mut d, &mut b, seg);
                Some(pick!(wide, mem, f_imul))
            }
            op @ (0xB6 | 0xB7 | 0xBE | 0xBF) if wide == 4 => {
                let mem = modrm(&mut d, &mut b, seg);
                let from = if op & 1 == 0 { 1 } else { 2 };
                Some(if op < 0xBE { pick!(from, mem, f_movx, false) } else { pick!(from, mem, f_movx, true) })
            }
            _ => None,
        },
        _ => None,
    };
    if run.is_none() || b.pos > LEN {
        return EMPTY;
    }
    d.run = run;
    d.len = b.pos as u8;
    d
}

fn jcc(c: u8) -> Handler {
    match c {
        2 => Cpu::f_jcc::<2>,
        3 => Cpu::f_jcc::<3>,
        4 => Cpu::f_jcc::<4>,
        5 => Cpu::f_jcc::<5>,
        6 => Cpu::f_jcc::<6>,
        7 => Cpu::f_jcc::<7>,
        8 => Cpu::f_jcc::<8>,
        9 => Cpu::f_jcc::<9>,
        12 => Cpu::f_jcc::<12>,
        13 => Cpu::f_jcc::<13>,
        14 => Cpu::f_jcc::<14>,
        15 => Cpu::f_jcc::<15>,
        _ => Cpu::f_jcc::<16>,
    }
}

impl Cpu {
    /// Execute instructions until `limit` cycles, an event other than
    /// [`Step::Ok`], or a device asking for attention.
    pub fn run_slice(&mut self, bus: &mut Bus, limit: u64) -> Step {
        let mut cache = std::mem::take(&mut self.cache);
        let r = self.run_cached(bus, limit, &mut cache);
        self.cache = cache;
        r
    }

    #[inline(always)]
    fn run_cached(&mut self, bus: &mut Bus, limit: u64, cache: &mut Cache) -> Step {
        let cache: &mut [Decoded; SIZE] = cache.as_mut_slice().try_into().unwrap();
        loop {
            let s = match self.cached(bus, cache) {
                Some(d) => self.step_cached(bus, d),
                None => self.step(bus),
            };
            if s != Step::Ok || self.cycles >= limit || bus.dev.int_dirty || bus.dev.reset_request {
                return s;
            }
        }
    }

    /// The decoded instruction at CS:EIP, if there is one for it.
    #[inline(always)]
    fn cached<'a>(&mut self, bus: &Bus, cache: &'a mut [Decoded; SIZE]) -> Option<&'a Decoded> {
        let cs = &self.seg[CS];
        let lin = cs.base.wrapping_add(self.eip);
        let off = (lin & 0xFFF) as usize;
        if !cs.big() || off > 0x1000 - LEN || self.halted || self.eflags & TF != 0 || cfg!(feature = "history") {
            return None;
        }
        if lin >> 12 != self.fetch_page {
            let p = self.tlb_ram(lin, 1, false)?;
            if self.trace {
                return None;
            }
            self.fetch_page = lin >> 12;
            self.fetch_base = p & !0xFFF;
        }
        let limit = self.seg[CS].limit;
        let p = self.fetch_base + off;
        let code: &[u8; LEN] = bus.ram[p..p + LEN].try_into().unwrap();
        let bytes = u64::from_le_bytes(*code);
        let tag = (p / SIZE) as u16 + 1;
        let d = &mut cache[p & (SIZE - 1)];
        if d.tag != tag || (bytes ^ d.bytes) << (64 - d.len as u32 * 8) != 0 {
            *d = decode(code);
            d.tag = tag;
            d.bytes = bytes;
        }
        let last = self.eip.wrapping_add(d.len as u32).wrapping_sub(1);
        (d.run.is_some() && last <= limit && last >= self.eip).then_some(d)
    }

    #[inline(always)]
    fn step_cached(&mut self, bus: &mut Bus, d: &Decoded) -> Step {
        self.eip_start = self.eip;
        self.esp_start = self.r[ESP];
        self.inhibit = false;
        self.icount += 1;
        self.cycles += 1 + self.slow as u64;
        self.eip += d.len as u32;
        let Some(run) = d.run else { return Step::Ok };
        match run(self, bus, d) {
            Ok(()) => {
                self.eflags &= !RF;
                Step::Ok
            }
            Err(f) => self.cached_fault(bus, f),
        }
    }

    #[cold]
    fn cached_fault(&mut self, bus: &mut Bus, f: Fault) -> Step {
        self.o32 = true;
        self.a32 = true;
        self.seg_ovr = None;
        self.rep = 0;
        self.lock = false;
        self.trap_pending = None;
        self.eip = self.eip_start;
        self.r[ESP] = self.esp_start;
        if self.exception(bus, f) { Step::Ok } else { Step::Shutdown }
    }

    // ------------------------------------------------------------ handlers

    #[inline(always)]
    fn address(&self, d: &Decoded) -> u32 {
        let mut a = d.disp;
        if d.base < NONE {
            a = a.wrapping_add(self.r[d.base as usize & 7]);
        }
        if d.index < NONE {
            a = a.wrapping_add(self.r[d.index as usize & 7] << d.scale);
        }
        a
    }

    #[inline(always)]
    fn operand<const MEM: bool>(&self, d: &Decoded) -> Ea {
        if MEM {
            Ea { md: 0, reg: d.reg, rm: d.base, seg: d.seg as usize, off: self.address(d) }
        } else {
            Ea { md: 3, reg: d.reg, rm: d.base, seg: DS, off: 0 }
        }
    }

    #[inline(always)]
    fn f_alu<const OP: u8, const SZ: u8, const MEM: bool>(&mut self, bus: &mut Bus, d: &Decoded, b: u32) -> R<()> {
        let ea = self.operand::<MEM>(d);
        if OP == 7 {
            let a = self.rm_read(bus, &ea, SZ)?;
            self.alu(7, a, b, SZ);
            Ok(())
        } else {
            let a = self.rm_read_rmw(bus, &ea, SZ)?;
            let r = self.alu(OP, a, b, SZ);
            self.rm_write(bus, &ea, SZ, r)
        }
    }

    fn f_alu_rm_r<const OP: u8, const SZ: u8, const MEM: bool>(&mut self, bus: &mut Bus, d: &Decoded) -> R<()> {
        let b = self.get_reg(d.reg as usize & 7, SZ);
        self.f_alu::<OP, SZ, MEM>(bus, d, b)
    }

    fn f_alu_rm_i<const OP: u8, const SZ: u8, const MEM: bool>(&mut self, bus: &mut Bus, d: &Decoded) -> R<()> {
        self.f_alu::<OP, SZ, MEM>(bus, d, d.imm)
    }

    fn f_alu_r_rm<const OP: u8, const SZ: u8, const MEM: bool>(&mut self, bus: &mut Bus, d: &Decoded) -> R<()> {
        let ea = self.operand::<MEM>(d);
        let b = self.rm_read(bus, &ea, SZ)?;
        let reg = d.reg as usize & 7;
        let a = self.get_reg(reg, SZ);
        let r = self.alu(OP, a, b, SZ);
        if OP != 7 {
            self.set_reg(reg, SZ, r);
        }
        Ok(())
    }

    fn f_test<const SZ: u8, const MEM: bool>(&mut self, bus: &mut Bus, d: &Decoded) -> R<()> {
        let ea = self.operand::<MEM>(d);
        let a = self.rm_read(bus, &ea, SZ)?;
        let b = self.get_reg(d.reg as usize & 7, SZ);
        self.alu(4, a, b, SZ);
        Ok(())
    }

    fn f_test_i<const SZ: u8, const MEM: bool>(&mut self, bus: &mut Bus, d: &Decoded) -> R<()> {
        let ea = self.operand::<MEM>(d);
        let a = self.rm_read(bus, &ea, SZ)?;
        self.alu(4, a, d.imm, SZ);
        Ok(())
    }

    fn f_inc<const SZ: u8, const MEM: bool>(&mut self, bus: &mut Bus, d: &Decoded) -> R<()> {
        let ea = self.operand::<MEM>(d);
        let v = self.rm_read_rmw(bus, &ea, SZ)?;
        let r = self.inc(v, SZ);
        self.rm_write(bus, &ea, SZ, r)
    }

    fn f_dec<const SZ: u8, const MEM: bool>(&mut self, bus: &mut Bus, d: &Decoded) -> R<()> {
        let ea = self.operand::<MEM>(d);
        let v = self.rm_read_rmw(bus, &ea, SZ)?;
        let r = self.dec(v, SZ);
        self.rm_write(bus, &ea, SZ, r)
    }

    fn f_shift<const CL: bool, const SZ: u8, const MEM: bool>(&mut self, bus: &mut Bus, d: &Decoded) -> R<()> {
        let ea = self.operand::<MEM>(d);
        let v = self.rm_read_rmw(bus, &ea, SZ)?;
        let count = if CL { self.r[ECX] & 0xFF } else { d.imm };
        let r = self.shift(d.reg, v, count, SZ);
        if count & 0x1F != 0 {
            self.rm_write(bus, &ea, SZ, r)?;
        }
        self.cycles += 1;
        Ok(())
    }

    fn f_group3<const SZ: u8, const MEM: bool>(&mut self, bus: &mut Bus, d: &Decoded) -> R<()> {
        let ea = self.operand::<MEM>(d);
        self.group3(bus, &ea, SZ)
    }

    fn f_imul<const SZ: u8, const MEM: bool>(&mut self, bus: &mut Bus, d: &Decoded) -> R<()> {
        let ea = self.operand::<MEM>(d);
        let b = self.rm_read(bus, &ea, SZ)?;
        let reg = d.reg as usize & 7;
        let a = self.get_reg(reg, SZ);
        let r = self.imul2(a, b, SZ);
        self.set_reg(reg, SZ, r);
        self.cycles += 12;
        Ok(())
    }

    fn f_mov_rm_r<const SZ: u8, const MEM: bool>(&mut self, bus: &mut Bus, d: &Decoded) -> R<()> {
        let ea = self.operand::<MEM>(d);
        let v = self.get_reg(d.reg as usize & 7, SZ);
        self.rm_write(bus, &ea, SZ, v)
    }

    fn f_mov_r_rm<const SZ: u8, const MEM: bool>(&mut self, bus: &mut Bus, d: &Decoded) -> R<()> {
        let ea = self.operand::<MEM>(d);
        let v = self.rm_read(bus, &ea, SZ)?;
        self.set_reg(d.reg as usize & 7, SZ, v);
        Ok(())
    }

    /// MOV from an absolute address to the accumulator.
    fn f_load<const SZ: u8, const MEM: bool>(&mut self, bus: &mut Bus, d: &Decoded) -> R<()> {
        let v = self.rd(bus, d.seg as usize, d.disp, SZ)?;
        self.set_reg(EAX, SZ, v);
        Ok(())
    }

    fn f_mov_rm_i<const SZ: u8, const MEM: bool>(&mut self, bus: &mut Bus, d: &Decoded) -> R<()> {
        let ea = self.operand::<MEM>(d);
        self.rm_write(bus, &ea, SZ, d.imm)
    }

    /// MOVZX and MOVSX to 32 bits.
    fn f_movx<const SIGNED: bool, const SZ: u8, const MEM: bool>(&mut self, bus: &mut Bus, d: &Decoded) -> R<()> {
        let ea = self.operand::<MEM>(d);
        let v = self.rm_read(bus, &ea, SZ)?;
        self.r[d.reg as usize & 7] = if SIGNED { alu::sext(v, SZ) } else { v };
        Ok(())
    }

    fn f_lea(&mut self, _: &mut Bus, d: &Decoded) -> R<()> {
        self.r[d.reg as usize & 7] = self.address(d);
        Ok(())
    }

    fn f_nop(&mut self, _: &mut Bus, _: &Decoded) -> R<()> {
        Ok(())
    }

    fn f_cdq(&mut self, _: &mut Bus, _: &Decoded) -> R<()> {
        self.r[EDX] = (self.r[EAX] as i32 >> 31) as u32;
        Ok(())
    }

    fn f_push<const MEM: bool>(&mut self, bus: &mut Bus, d: &Decoded) -> R<()> {
        let ea = self.operand::<MEM>(d);
        let v = self.rm_read(bus, &ea, 4)?;
        self.push32(bus, v)
    }

    fn f_push_i(&mut self, bus: &mut Bus, d: &Decoded) -> R<()> {
        self.push32(bus, d.imm)
    }

    fn f_pop(&mut self, bus: &mut Bus, d: &Decoded) -> R<()> {
        self.cycles += 3;
        let v = self.pop32(bus)?;
        self.r[d.base as usize & 7] = v;
        Ok(())
    }

    fn f_leave(&mut self, bus: &mut Bus, _: &Decoded) -> R<()> {
        let bp = if self.stack32() { self.r[EBP] } else { self.r[EBP] & 0xFFFF };
        let v = self.rd32(bus, SS, bp)?;
        self.set_sp(bp.wrapping_add(4));
        self.r[EBP] = v;
        Ok(())
    }

    #[inline(always)]
    fn jump32(&mut self, target: u32) -> R<()> {
        if target > self.seg[CS].limit {
            return Err(gp(0));
        }
        self.eip = target;
        Ok(())
    }

    /// Conditional jump; the parameter is the condition, or 16 for the one
    /// in the decoded instruction.
    fn f_jcc<const C: u8>(&mut self, _: &mut Bus, d: &Decoded) -> R<()> {
        if self.cond(if C < 16 { C } else { d.reg }) {
            self.jump32(self.eip.wrapping_add(d.imm))?;
            self.cycles += 2;
        }
        Ok(())
    }

    fn f_setcc<const MEM: bool>(&mut self, bus: &mut Bus, d: &Decoded) -> R<()> {
        let ea = self.operand::<MEM>(d);
        let v = self.cond(d.reg) as u32;
        self.rm_write(bus, &ea, 1, v)
    }

    fn f_jmp(&mut self, _: &mut Bus, d: &Decoded) -> R<()> {
        self.jump32(self.eip.wrapping_add(d.imm))?;
        self.cycles += 2;
        Ok(())
    }

    fn f_jmp_rm<const MEM: bool>(&mut self, bus: &mut Bus, d: &Decoded) -> R<()> {
        let ea = self.operand::<MEM>(d);
        let t = self.rm_read(bus, &ea, 4)?;
        self.jump32(t)?;
        self.cycles += 3;
        Ok(())
    }

    #[inline(always)]
    fn call32(&mut self, bus: &mut Bus, target: u32) -> R<()> {
        if target > self.seg[CS].limit {
            return Err(gp(0));
        }
        self.push32(bus, self.eip)?;
        self.eip = target;
        Ok(())
    }

    fn f_call(&mut self, bus: &mut Bus, d: &Decoded) -> R<()> {
        self.call32(bus, self.eip.wrapping_add(d.imm))?;
        self.cycles += 2;
        Ok(())
    }

    fn f_call_rm<const MEM: bool>(&mut self, bus: &mut Bus, d: &Decoded) -> R<()> {
        let ea = self.operand::<MEM>(d);
        let t = self.rm_read(bus, &ea, 4)?;
        self.call32(bus, t)?;
        self.cycles += 3;
        Ok(())
    }

    fn f_ret(&mut self, bus: &mut Bus, d: &Decoded) -> R<()> {
        let t = self.pop32(bus)?;
        self.jump32(t)?;
        let sp = self.sp().wrapping_add(d.imm);
        self.set_sp(sp);
        self.cycles += 4;
        Ok(())
    }
}
