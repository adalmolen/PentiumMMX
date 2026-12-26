//! Runs every MMX instruction through the CPU decoder and compares the
//! result with the processor this test runs on (x86-64 only).
#![cfg(target_arch = "x86_64")]

use pcmmx::bus::Bus;
use pcmmx::cpu::{Cpu, EAX, EBX, ECX, EDX};
use std::arch::asm;

const CODE: usize = 0x1000;

fn machine(code: &[u8]) -> (Cpu, Bus) {
    let mut bus = Bus::new_flat();
    let jmp = [0xEA, 0x00, 0x10, 0x00, 0x00];
    bus.ram[0xFFFF0..0xFFFF5].copy_from_slice(&jmp);
    bus.sysrom[0x1FFF0..0x1FFF5].copy_from_slice(&jmp);
    bus.ram[CODE..CODE + code.len()].copy_from_slice(code);
    let mut cpu = Cpu::new();
    cpu.step(&mut bus);
    (cpu, bus)
}

fn mm(cpu: &Cpu, i: usize) -> u64 {
    cpu.fpu.regs[i].man
}

/// `op mm0, mm1` in the emulator, and `op mm0, [2008h]`.
fn emulated(op: u8, a: u64, b: u64) -> (u64, u64) {
    let mut r = [0u64; 2];
    for (k, last) in [[0x0F, op, 0xC1, 0x90, 0x90], [0x0F, op, 0x06, 0x08, 0x20]].into_iter().enumerate() {
        let mut code = vec![0x0F, 0x6F, 0x06, 0x00, 0x20, 0x0F, 0x6F, 0x0E, 0x08, 0x20];
        code.extend(last);
        let (mut cpu, mut bus) = machine(&code);
        bus.ram[0x2000..0x2008].copy_from_slice(&a.to_le_bytes());
        bus.ram[0x2008..0x2010].copy_from_slice(&b.to_le_bytes());
        for _ in 0..3 {
            cpu.step(&mut bus);
        }
        assert!(cpu.eip == CODE as u32 + if k == 0 { 13 } else { 15 }, "op {op:02X} faulted");
        r[k] = mm(&cpu, 0);
    }
    (r[0], r[1])
}

macro_rules! host {
    ($op:literal, $a:expr, $b:expr) => {{
        let r: u64;
        unsafe {
            asm!("movq mm0, {a}", "movq mm1, {b}", concat!($op, " mm0, mm1"), "movq {a}, mm0", "emms",
                a = inout(reg) $a => r, b = in(reg) $b,
                out("mm0") _, out("mm1") _, out("mm2") _, out("mm3") _, out("mm4") _, out("mm5") _, out("mm6") _, out("mm7") _,
                out("st(0)") _, out("st(1)") _, out("st(2)") _, out("st(3)") _, out("st(4)") _, out("st(5)") _, out("st(6)") _, out("st(7)") _);
        }
        r
    }};
}

macro_rules! table {
    ($($code:literal $name:literal),* $(,)?) => {
        fn check(a: u64, b: u64) {
            $(
                let want = host!($name, a, b);
                let got = emulated($code, a, b);
                assert_eq!(got, (want, want), "{} {a:016x} {b:016x}: want {want:016x}", $name);
            )*
        }
    };
}

table! {
    0x60 "punpcklbw", 0x61 "punpcklwd", 0x62 "punpckldq", 0x63 "packsswb", 0x64 "pcmpgtb", 0x65 "pcmpgtw",
    0x66 "pcmpgtd", 0x67 "packuswb", 0x68 "punpckhbw", 0x69 "punpckhwd", 0x6A "punpckhdq", 0x6B "packssdw",
    0x74 "pcmpeqb", 0x75 "pcmpeqw", 0x76 "pcmpeqd", 0xD1 "psrlw", 0xD2 "psrld", 0xD3 "psrlq", 0xD5 "pmullw",
    0xD8 "psubusb", 0xD9 "psubusw", 0xDB "pand", 0xDC "paddusb", 0xDD "paddusw", 0xDF "pandn", 0xE1 "psraw",
    0xE2 "psrad", 0xE5 "pmulhw", 0xE8 "psubsb", 0xE9 "psubsw", 0xEB "por", 0xEC "paddsb", 0xED "paddsw",
    0xEF "pxor", 0xF1 "psllw", 0xF2 "pslld", 0xF3 "psllq", 0xF5 "pmaddwd", 0xF8 "psubb", 0xF9 "psubw",
    0xFA "psubd", 0xFC "paddb", 0xFD "paddw", 0xFE "paddd",
}

#[test]
fn same_as_the_host() {
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let special = [0, u64::MAX, 0x8000_8000_8000_8000, 0x7FFF_7FFF_7FFF_7FFF, 0x8080_8080_8080_8080, 0x7F80_0001_FFFF_0000];
    for a in special {
        for b in special {
            check(a, b);
        }
    }
    for i in 0..60 {
        let (a, b) = (next(), next());
        check(a, b);
        check(a, i); // shift counts
    }
}

#[test]
fn shifts_by_constant_and_moves() {
    // movq mm3,[2000h]; psraw mm3,3; movd eax,mm3; movd mm4,eax; movq [2010h],mm3; emms
    let code = [0x0F, 0x6F, 0x1E, 0x00, 0x20, 0x0F, 0x71, 0xE3, 0x03, 0x0F, 0x7E, 0xD8, 0x0F, 0x6E, 0xE0, 0x0F, 0x7F, 0x1E, 0x10, 0x20, 0x0F, 0x77];
    let (mut cpu, mut bus) = machine(&code);
    bus.ram[0x2000..0x2008].copy_from_slice(&0x8000_0010_7FFF_FFF0u64.to_le_bytes());
    for _ in 0..5 {
        cpu.step(&mut bus);
    }
    let want = 0xF000_0002_0FFF_FFFEu64;
    assert_eq!(mm(&cpu, 3), want);
    assert_eq!(cpu.r[EAX], want as u32);
    assert_eq!(mm(&cpu, 4), want as u32 as u64);
    assert_eq!(bus.ram[0x2010..0x2018], want.to_le_bytes());
    assert_eq!((cpu.fpu.tag, cpu.fpu.regs[3].exp, cpu.fpu.top), (0, 0x7FFF, 0));
    cpu.step(&mut bus);
    assert_eq!(cpu.fpu.tag, 0xFFFF);
}

#[test]
fn pentium_instructions() {
    // cpuid; rdtsc; cmpxchg8b [2000h] twice
    let code = [0x0F, 0xA2, 0x0F, 0x31, 0x0F, 0xC7, 0x0E, 0x00, 0x20, 0x0F, 0xC7, 0x0E, 0x00, 0x20];
    let (mut cpu, mut bus) = machine(&code);
    cpu.r[EAX] = 1;
    cpu.step(&mut bus);
    assert_eq!((cpu.r[EAX], cpu.r[EDX]), (0x543, 0x8001BF));
    cpu.step(&mut bus);
    assert!(cpu.r[EAX] > 0 && cpu.r[EAX] < 1000);
    bus.ram[0x2000..0x2008].copy_from_slice(&0x1122_3344_5566_7788u64.to_le_bytes());
    cpu.r[ECX] = 0xAABB_CCDD;
    cpu.r[EBX] = 0xEEFF_0011;
    cpu.step(&mut bus);
    assert_eq!((cpu.r[EDX], cpu.r[EAX], cpu.eflags & 0x40), (0x1122_3344, 0x5566_7788, 0));
    cpu.step(&mut bus);
    assert_eq!(bus.ram[0x2000..0x2008], 0xAABB_CCDD_EEFF_0011u64.to_le_bytes());
    assert_ne!(cpu.eflags & 0x40, 0);
}
