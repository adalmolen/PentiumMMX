//! The 2D side of the S3 ViRGE's S3D engine: bit blits (from the screen or
//! from the CPU), rectangle fills and lines, programmed through the
//! memory-mapped registers A000h-ADFFh. The 3D triangle engine and the
//! polygon fill are not modelled; their registers can be written, but
//! nothing is drawn.

use super::vga::{VRAM_MASK, VRAM_SIZE};

// register offsets within a command group (A400h blit, A800h line)
const SRC_BASE: usize = 0x0D4;
const DST_BASE: usize = 0x0D8;
const CLIP_L_R: usize = 0x0DC;
const CLIP_T_B: usize = 0x0E0;
const STRIDE: usize = 0x0E4;
const MONO_PAT_0: usize = 0x0E8;
const MONO_PAT_1: usize = 0x0EC;
const PAT_BG: usize = 0x0F0;
const PAT_FG: usize = 0x0F4;
const SRC_BG: usize = 0x0F8;
const SRC_FG: usize = 0x0FC;
const CMD_SET: usize = 0x100;
const SIZE: usize = 0x104;
const SRC_XY: usize = 0x108;
const DST_XY: usize = 0x10C;
const LINE_ENDS: usize = 0x16C;
const LINE_DX: usize = 0x170;
const LINE_X: usize = 0x174;
const LINE_Y: usize = 0x178;
const LINE_COUNT: usize = 0x17C;

const BLIT: usize = 0x400;
const LINE: usize = 0x800;
const COLOR_PATTERN: usize = 0x100;

/// A blit that waits for image data from the CPU.
struct Transfer {
    row: Vec<u8>,
    /// bytes the CPU sends for each row, padding included
    row_len: usize,
    /// bytes to skip at the start of the first row
    skip: usize,
    y: i32,
}

pub struct Engine {
    /// registers A000h-AFFFh
    reg: Vec<u32>,
    transfer: Option<Transfer>,
    pub trace: bool,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

/// The parameters of a drawing command, taken from its register group.
struct Job {
    cmd: u32,
    bytes: usize,
    src_base: usize,
    dst_base: usize,
    src_stride: usize,
    dst_stride: usize,
    clip: Option<[i32; 4]>,
}

impl Job {
    fn rop(&self) -> u8 {
        (self.cmd >> 17) as u8
    }

    fn visible(&self, x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && self.clip.is_none_or(|[l, r, t, b]| x >= l && x <= r && y >= t && y <= b)
    }

    fn dst(&self, x: i32, y: i32) -> usize {
        self.dst_base + y as usize * self.dst_stride + x as usize * self.bytes
    }

    fn src(&self, x: i32, y: i32) -> usize {
        self.src_base + y as usize * self.src_stride + x as usize * self.bytes
    }
}

/// Windows ternary raster operation on whole pixels.
fn rop3(rop: u8, p: u32, s: u32, d: u32) -> u32 {
    match rop {
        0xCC => s,
        0xF0 => p,
        0x55 => !d,
        0x66 => s ^ d,
        0x5A => p ^ d,
        _ => {
            let mut r = 0;
            for i in 0..8 {
                if rop & (1 << i) != 0 {
                    r |= if i & 4 != 0 { p } else { !p } & if i & 2 != 0 { s } else { !s } & if i & 1 != 0 { d } else { !d };
                }
            }
            r
        }
    }
}

fn get(vram: &[u8], a: usize, bytes: usize) -> u32 {
    (0..bytes).fold(0, |v, i| v | (vram[(a + i) & VRAM_MASK] as u32) << (i * 8))
}

fn put(vram: &mut [u8], a: usize, bytes: usize, v: u32) {
    for i in 0..bytes {
        vram[(a + i) & VRAM_MASK] = (v >> (i * 8)) as u8;
    }
}

impl Engine {
    pub fn new() -> Engine {
        Engine { reg: vec![0; 0x400], transfer: None, trace: std::env::var_os("PCMMX_TRACE_S3D").is_some() }
    }

    pub fn read(&self, off: u32) -> u32 {
        self.reg[(off as usize & 0xFFF) >> 2]
    }

    fn r(&self, group: usize, r: usize) -> u32 {
        self.reg[(group + r) >> 2]
    }

    /// Write a register (offset from A000h). A command runs when it is
    /// written, or with autoexecute when the last coordinate register is.
    pub fn write(&mut self, off: u32, v: u32, vram: &mut [u8]) {
        let off = off as usize & 0xFFC;
        self.reg[off >> 2] = v;
        let group = off & 0xC00;
        let last = match group {
            BLIT => DST_XY,
            LINE => LINE_COUNT,
            _ => return,
        };
        let r = off - group;
        let auto = self.r(group, CMD_SET) & 1 != 0;
        if r == CMD_SET && !auto || r == last && auto {
            self.run(group, vram);
        }
    }

    fn job(&self, group: usize) -> Job {
        let cmd = self.r(group, CMD_SET);
        let stride = self.r(group, STRIDE);
        let (lr, tb) = (self.r(group, CLIP_L_R), self.r(group, CLIP_T_B));
        let hi = |v: u32| (v >> 16 & 0x7FF) as i32;
        let lo = |v: u32| (v & 0x7FF) as i32;
        Job {
            cmd,
            bytes: ((cmd >> 2 & 7) as usize + 1).min(3),
            src_base: self.r(group, SRC_BASE) as usize & VRAM_MASK & !7,
            dst_base: self.r(group, DST_BASE) as usize & VRAM_MASK & !7,
            src_stride: stride as usize & 0xFF8,
            dst_stride: (stride >> 16) as usize & 0xFF8,
            clip: (cmd & 2 != 0).then(|| [hi(lr), lo(lr), hi(tb), lo(tb)]),
        }
    }

    fn run(&mut self, group: usize, vram: &mut [u8]) {
        let job = self.job(group);
        self.transfer = None;
        if self.trace {
            eprintln!("s3d: {:08X} size {:08X} src {:08X} dst {:08X} stride {:08X} fg {:08X}", job.cmd, self.r(group, SIZE), self.r(group, SRC_XY), self.r(group, DST_XY), self.r(group, STRIDE), self.r(group, PAT_FG));
        }
        if job.cmd & 0x20 == 0 {
            return;
        }
        match job.cmd >> 27 & 0x1F {
            0 if job.cmd & 0x40 != 0 => self.start_transfer(&job),
            0 => self.blit(&job, vram),
            2 => self.fill(&job, vram),
            3 => self.line(&job, vram),
            _ => {}
        }
    }

    fn size(&self) -> (i32, i32) {
        let v = self.r(BLIT, SIZE);
        ((v >> 16 & 0x7FF) as i32 + 1, (v & 0x7FF) as i32)
    }

    fn point(&self, r: usize) -> (i32, i32) {
        let v = self.r(BLIT, r);
        ((v >> 16 & 0x7FF) as i32, (v & 0x7FF) as i32)
    }

    /// Pattern colour for a pixel of a blit.
    fn pattern(&self, job: &Job, x: i32, y: i32) -> u32 {
        let (px, py) = (x as usize & 7, y as usize & 7);
        if job.cmd & 0x100 != 0 {
            let row = self.r(BLIT, if py < 4 { MONO_PAT_0 } else { MONO_PAT_1 }) >> ((py & 3) * 8);
            return self.r(BLIT, if row & (0x80 >> px) != 0 { PAT_FG } else { PAT_BG });
        }
        let a = (py * 8 + px) * job.bytes;
        let byte = |i: usize| (self.reg[(COLOR_PATTERN + a + i) >> 2] >> ((a + i & 3) * 8) & 0xFF) << (i * 8);
        (0..job.bytes).fold(0, |v, i| v | byte(i))
    }

    fn fill(&self, job: &Job, vram: &mut [u8]) {
        let (w, h) = self.size();
        let (x0, y0) = self.point(DST_XY);
        let color = self.r(BLIT, PAT_FG);
        let rop = job.rop();
        for y in y0..y0 + h {
            for x in x0..x0 + w {
                if job.visible(x, y) {
                    let a = job.dst(x, y);
                    let d = if rop == 0xF0 { 0 } else { get(vram, a, job.bytes) };
                    put(vram, a, job.bytes, rop3(rop, color, 0, d));
                }
            }
        }
    }

    fn blit(&self, job: &Job, vram: &mut [u8]) {
        let (w, h) = self.size();
        let (sx, sy) = self.point(SRC_XY);
        let (dx, dy) = self.point(DST_XY);
        let xs = if job.cmd & 1 << 25 != 0 { 1 } else { -1 };
        let ys = if job.cmd & 1 << 26 != 0 { 1 } else { -1 };
        let rop = job.rop();
        // plain copies that stay inside the memory: whole rows at a time
        if rop == 0xCC && job.clip.is_none() && job.cmd & 0x280 == 0 {
            let left = if xs > 0 { 0 } else { w - 1 };
            let n = w as usize * job.bytes;
            let rows = |y: i32| (job.src((sx - left).max(0), (sy + y * ys).max(0)), job.dst((dx - left).max(0), (dy + y * ys).max(0)));
            if (0..h).all(|y| rows(y).0 + n <= VRAM_SIZE && rows(y).1 + n <= VRAM_SIZE) {
                for y in 0..h {
                    let (s, d) = rows(y);
                    vram.copy_within(s..s + n, d);
                }
                return;
            }
        }
        for y in 0..h {
            for x in 0..w {
                let (px, py) = (dx + x * xs, dy + y * ys);
                let (qx, qy) = (sx + x * xs, sy + y * ys);
                if qx < 0 || qy < 0 || !job.visible(px, py) {
                    continue;
                }
                let s = if job.cmd & 0x80 != 0 {
                    let a = job.src_base + qy as usize * job.src_stride + qx as usize / 8;
                    self.expand(job, vram[a & VRAM_MASK] & (0x80 >> (qx & 7)) != 0)
                } else {
                    self.key(job, get(vram, job.src(qx, qy), job.bytes))
                };
                self.pixel(job, vram, px, py, s);
            }
        }
    }

    /// Colour of a monochrome source bit; None where it is transparent.
    fn expand(&self, job: &Job, set: bool) -> Option<u32> {
        if !set && job.cmd & 0x200 != 0 {
            return None;
        }
        Some(self.r(BLIT, if set { SRC_FG } else { SRC_BG }))
    }

    /// Colour source pixel; None if it has the transparent colour.
    fn key(&self, job: &Job, s: u32) -> Option<u32> {
        let mask = (1u32 << (job.bytes * 8)) - 1;
        (job.cmd & 0x200 == 0 || s != self.r(BLIT, SRC_FG) & mask).then_some(s)
    }

    fn pixel(&self, job: &Job, vram: &mut [u8], x: i32, y: i32, s: Option<u32>) {
        let Some(s) = s else { return };
        let a = job.dst(x, y);
        let rop = job.rop();
        let v = if rop == 0xCC { s } else { rop3(rop, self.pattern(job, x, y), s, get(vram, a, job.bytes)) };
        put(vram, a, job.bytes, v);
    }

    fn start_transfer(&mut self, job: &Job) {
        let (w, _) = self.size();
        let n = if job.cmd & 0x80 != 0 { (w as usize).div_ceil(8) } else { w as usize * job.bytes };
        let align = 1usize << (job.cmd >> 10 & 3).min(2);
        let skip = (job.cmd >> 12 & 3) as usize;
        self.transfer = Some(Transfer { row: Vec::new(), row_len: n.next_multiple_of(align), skip, y: 0 });
    }

    /// Image data written by the CPU.
    pub fn image_data(&mut self, data: &[u8], vram: &mut [u8]) {
        let Some(mut t) = self.transfer.take() else { return };
        let job = self.job(BLIT);
        let (w, h) = self.size();
        let (dx, dy) = self.point(DST_XY);
        for &b in data {
            if t.skip > 0 {
                t.skip -= 1;
                continue;
            }
            t.row.push(b);
            if t.row.len() < t.row_len {
                continue;
            }
            let y = if job.cmd & 1 << 26 != 0 { dy + t.y } else { dy - t.y };
            for x in 0..w {
                if !job.visible(dx + x, y) {
                    continue;
                }
                let s = if job.cmd & 0x80 != 0 {
                    self.expand(&job, t.row[x as usize / 8] & (0x80 >> (x & 7)) != 0)
                } else {
                    let a = x as usize * job.bytes;
                    self.key(&job, (0..job.bytes).fold(0, |v, i| v | (t.row[a + i] as u32) << (i * 8)))
                };
                self.pixel(&job, vram, dx + x, y, s);
            }
            t.row.clear();
            t.y += 1;
            if t.y >= h {
                return;
            }
        }
        self.transfer = Some(t);
    }

    /// Lines run from the bottom scan line up. On every line the pixels from
    /// the end of the previous line's run up to the interpolated x are drawn.
    fn line(&self, job: &Job, vram: &mut [u8]) {
        let ends = self.r(LINE, LINE_ENDS);
        let (first, last) = ((ends >> 16) as i16 as i32, ends as i16 as i32);
        let step = self.r(LINE, LINE_DX) as i32 as i64;
        let start = self.r(LINE, LINE_X) as i32 as i64;
        let y0 = (self.r(LINE, LINE_Y) & 0x7FF) as i32;
        let count = self.r(LINE, LINE_COUNT);
        let right = count & 0x8000_0000 != 0;
        let rows = (count & 0x7FF) as i32;
        let color = self.r(LINE, PAT_FG);
        let rop = job.rop();
        let mut from = first;
        for i in 0..rows {
            let y = y0 - i;
            let to = if i == rows - 1 { last } else { ((start + i as i64 * step) >> 20) as i32 };
            if right == (from > to) {
                from = to;
            }
            for x in from.min(to)..=from.max(to) {
                if job.visible(x, y) {
                    let a = job.dst(x, y);
                    let d = get(vram, a, job.bytes);
                    put(vram, a, job.bytes, rop3(rop, color, 0, d));
                }
            }
            from = if right { to + 1 } else { to - 1 };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const L: u32 = 0x800;

    fn engine() -> (Engine, Vec<u8>) {
        let mut e = Engine::new();
        let mut v = vec![0; VRAM_SIZE];
        for g in [0x400, L] {
            e.write(g + STRIDE as u32, 64 << 16 | 64, &mut v);
        }
        (e, v)
    }

    #[test]
    fn fill_and_overlapping_copy() {
        let (mut e, mut v) = engine();
        e.write(0x4F4, 7, &mut v);
        e.write(0x504, 1 << 16 | 2, &mut v);
        e.write(0x50C, 3 << 16 | 1, &mut v);
        e.write(0x500, 0x17E0_0120, &mut v);
        let set: Vec<usize> = (0..VRAM_SIZE).filter(|&i| v[i] == 7).collect();
        assert_eq!(set, [67, 68, 131, 132]);
        // one pixel to the right, from right to left
        v[67] = 1;
        v[68] = 2;
        e.write(0x504, 1 << 16 | 1, &mut v);
        e.write(0x508, 4 << 16 | 1, &mut v);
        e.write(0x50C, 5 << 16 | 1, &mut v);
        e.write(0x500, 0x0598_0020, &mut v);
        assert_eq!(v[66..71], [0, 1, 1, 2, 0]);
    }

    #[test]
    fn diagonal_line() {
        let (mut e, mut v) = engine();
        // from (1, 3) up to (5, 1), as the BeOS driver sets it up
        let step = (4 << 20) / 2;
        for (r, x) in [(0xF4, 9), (0x100, 0x19E0_0121), (0x170, step), (0x174, (1 << 20) + step / 2), (0x178, 3), (0x16C, 1 << 16 | 5), (0x17C, 0x8000_0003u32 as i32)] {
            e.write(L + r, x as u32, &mut v);
        }
        let set: Vec<usize> = (0..VRAM_SIZE).filter(|&i| v[i] == 9).collect();
        assert_eq!(set, [64 + 5, 128 + 3, 128 + 4, 192 + 1, 192 + 2]);
    }

    #[test]
    fn mono_image_from_the_cpu() {
        let (mut e, mut v) = engine();
        e.write(0x4F8, 1, &mut v);
        e.write(0x4FC, 2, &mut v);
        e.write(0x504, 3 << 16 | 2, &mut v);
        e.write(0x50C, 0, &mut v);
        e.write(0x500, 0x0798_00E0 | 2 << 10, &mut v);
        e.image_data(&[0xA0, 0, 0, 0, 0x50, 0, 0, 0], &mut v);
        assert_eq!(v[0..4], [2, 1, 2, 1]);
        assert_eq!(v[64..68], [1, 2, 1, 2]);
    }
}
