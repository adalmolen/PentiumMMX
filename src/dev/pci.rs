//! PCI configuration mechanism #1 (CF8h/CFCh) with the devices on bus 0:
//! the Intel 430TX host bridge, the functions of the PIIX4 south bridge
//! (ISA bridge and bus-master IDE), the S3 ViRGE and the network card.

pub const HOST: u8 = 0x00;
pub const ISA: u8 = 0x07 << 3;
pub const IDE: u8 = 0x07 << 3 | 1;
pub const VGA: u8 = 0x0A << 3;
pub const NET: u8 = 0x0B << 3;

/// Default I/O address of the bus-master IDE registers.
pub const BM_BASE: u16 = 0xF000;

/// Configuration space of one PCI function: the register values and, per
/// bit, whether software can change it.
struct Function {
    devfn: u8,
    reg: [u8; 256],
    mask: [u8; 256],
}

impl Function {
    fn new(devfn: u8, vendor: u16, device: u16, class: u32, revision: u8) -> Function {
        let mut f = Function { devfn, reg: [0; 256], mask: [0; 256] };
        f.reg[0..2].copy_from_slice(&vendor.to_le_bytes());
        f.reg[2..4].copy_from_slice(&device.to_le_bytes());
        f.reg[8..12].copy_from_slice(&(class << 8 | revision as u32).to_le_bytes());
        f.reg[7] = 0x02; // medium DEVSEL timing
        f.mask[0x0D] = 0xF8; // latency timer
        f
    }

    fn set(&mut self, off: usize, v: &[u8]) {
        self.reg[off..off + v.len()].copy_from_slice(v);
    }

    fn writable(&mut self, off: usize, m: &[u8]) {
        self.mask[off..off + m.len()].copy_from_slice(m);
    }

    fn dword(&self, off: usize) -> u32 {
        u32::from_le_bytes([self.reg[off], self.reg[off + 1], self.reg[off + 2], self.reg[off + 3]])
    }

    fn command(&self) -> u8 {
        self.reg[4]
    }
}

/// An entry of the POST device list.
pub struct Listed {
    pub devfn: u8,
    pub vendor: u16,
    pub device: u16,
    pub class: u32,
    pub irq: Option<u8>,
}

pub struct Pci {
    pub addr: u32,
    functions: Vec<Function>,
}

impl Default for Pci {
    fn default() -> Self {
        Self::new()
    }
}

impl Pci {
    pub fn new() -> Pci {
        let mut p = Pci { addr: 0, functions: Vec::new() };
        p.reset();
        p
    }

    /// The state in which the BIOS leaves the devices after POST.
    pub fn reset(&mut self) {
        self.addr = 0;
        // Intel 82439TX host bridge
        let mut host = Function::new(HOST, 0x8086, 0x7100, 0x06_0000, 0x01);
        host.set(0x04, &[0x06]);
        host.writable(0x50, &[0xFF; 0x30]);
        // Intel 82371AB (PIIX4) ISA bridge, first of several functions
        let mut isa = Function::new(ISA, 0x8086, 0x7110, 0x06_0100, 0x01);
        isa.set(0x04, &[0x07]);
        isa.set(0x0E, &[0x80]);
        isa.set(0x60, &[0x80; 4]); // PIRQ routing: off
        isa.writable(0x4C, &[0xFF; 0x40]);
        // its IDE controller at the standard addresses, with bus mastering
        let mut ide = Function::new(IDE, 0x8086, 0x7111, 0x01_0180, 0x01);
        ide.set(0x04, &[0x05]);
        ide.writable(0x04, &[0x05]);
        ide.set(0x20, &(BM_BASE as u32 | 1).to_le_bytes());
        ide.writable(0x20, &[0xF0, 0xFF]);
        ide.set(0x40, &[0x07, 0xA3, 0x07, 0xA3]); // both channels decoded
        ide.writable(0x40, &[0xFF; 5]);
        ide.writable(0x48, &[0xFF; 4]);
        // S3 ViRGE: 64 MB of memory space
        let mut vga = Function::new(VGA, 0x5333, 0x5631, 0x03_0000, 0x06);
        vga.set(0x04, &[0x03]);
        vga.writable(0x04, &[0x23]);
        vga.set(0x10, &crate::bus::LFB_BASE.to_le_bytes());
        vga.writable(0x10, &[0x00, 0x00, 0x00, 0xFC]);
        vga.set(0x2C, &[0x33, 0x53, 0x31, 0x56]);
        vga.set(0x3C, &[0xFF, 0x01, 0x04, 0xFF]);
        vga.writable(0x3C, &[0xFF]);
        // Realtek RTL8029: an NE2000 on the PCI bus
        let mut net = Function::new(NET, 0x10EC, 0x8029, 0x02_0000, 0x00);
        net.set(0x04, &[0x01]);
        net.writable(0x04, &[0x01]);
        net.set(0x10, &(super::ne2000::IO_BASE as u32 | 1).to_le_bytes());
        net.writable(0x10, &[0xE0, 0xFF]);
        net.set(0x2C, &[0xEC, 0x10, 0x29, 0x80]);
        net.set(0x3C, &[super::ne2000::IRQ, 0x01]);
        net.writable(0x3C, &[0xFF]);
        self.functions = vec![host, isa, ide, vga, net];
    }

    fn function(&self, devfn: u8) -> &Function {
        self.functions.iter().find(|f| f.devfn == devfn).unwrap()
    }

    fn addressed(&mut self) -> Option<&mut Function> {
        if self.addr & 0x80FF_0000 != 0x8000_0000 {
            return None;
        }
        let devfn = (self.addr >> 8) as u8;
        self.functions.iter_mut().find(|f| f.devfn == devfn)
    }

    pub fn read(&mut self, port: u16, size: u8) -> u32 {
        if (0xCF8..0xCFC).contains(&port) {
            return self.addr >> ((port - 0xCF8) * 8);
        }
        let off = (self.addr & 0xFC) as usize + (port - 0xCFC) as usize;
        let Some(f) = self.addressed() else { return 0xFFFF_FFFF };
        (0..size as usize).fold(0, |v, i| v | (f.reg[(off + i) & 0xFF] as u32) << (i * 8))
    }

    pub fn write(&mut self, port: u16, size: u8, v: u32) {
        if (0xCF8..0xCFC).contains(&port) {
            let sh = (port - 0xCF8) * 8;
            let mask = if size == 4 { u32::MAX } else { (1 << (size * 8)) - 1 };
            self.addr = (self.addr & !(mask << sh)) | (v & mask) << sh;
            return;
        }
        let off = (self.addr & 0xFC) as usize + (port - 0xCFC) as usize;
        let Some(f) = self.addressed() else { return };
        for i in 0..size as usize {
            let r = (off + i) & 0xFF;
            let b = (v >> (i * 8)) as u8;
            f.reg[r] = (f.reg[r] & !f.mask[r]) | (b & f.mask[r]);
        }
    }

    /// Base of the 64 MB memory window of the video card.
    pub fn vga_base(&self) -> u32 {
        self.function(VGA).dword(0x10)
    }

    /// I/O address of the bus-master IDE registers, when decoded.
    pub fn bm_base(&self) -> Option<u16> {
        let f = self.function(IDE);
        (f.command() & 1 != 0).then(|| f.dword(0x20) as u16 & 0xFFF0)
    }

    /// I/O address of the network card, when decoded.
    pub fn net_base(&self) -> Option<u16> {
        let f = self.function(NET);
        (f.command() & 1 != 0).then(|| f.dword(0x10) as u16 & 0xFFE0)
    }

    pub fn devices(&self) -> Vec<Listed> {
        let list = |f: &Function| Listed {
            devfn: f.devfn,
            vendor: f.dword(0) as u16,
            device: (f.dword(0) >> 16) as u16,
            class: f.dword(8) >> 8,
            irq: (f.reg[0x3D] != 0 && f.reg[0x3C] != 0xFF).then_some(f.reg[0x3C]),
        };
        self.functions.iter().map(list).collect()
    }
}
