# PC-MMX: a 1997 Pentium MMX PC for BeOS

PC-MMX recreates a fictional 1997 midi-tower PC with a Pentium MMX processor
at 200 MHz, 64 MB of memory (16 to 256 MB in the settings), a 2 GB hard
disk, an S3 ViRGE PCI video card, a Sound Blaster 16, a CD-ROM drive, a 3½"
diskette drive, a mouse and a PCI network card. It is made to run **BeOS 5**:
you install it from your own CD image. It comes with its own 17" SVGA monitor
on the screen, a beige tower with a red MHz display, LEDs and buttons, and
the sounds of the fans, hard disk, diskette and CD-ROM drives.

It is a self-contained program written in Rust with the help of Claude.ai,
based on its sister project PC-5x86. There is no DOSBox, 86Box, PCem, QEMU,
Bochs or any other emulator inside: the processor, BIOS, video card, sound
card, disks and the network are all written from scratch.

## Ready to run

There is nothing to install or build.

* **macOS** (Apple Silicon and Intel, macOS 11 or newer): unzip
  `pcmmx-macos-universal.zip` and drag **PC-MMX** to Applications. The app
  is not registered with Apple, so the first time macOS will not simply open
  it. Right-click (or Control-click) the app, choose **Open** and then
  **Open** again. If that does not work, go to System Settings > Privacy &
  Security and click **Open Anyway**. After that it starts with a normal
  double-click.
* **Windows** (10 and 11, 64-bit): unzip `pcmmx-windows-x64.zip` and
  double-click `pcmmx.exe`. If Windows SmartScreen shows a warning, click
  **More info** and then **Run anyway**. The first time you switch the
  network on, Windows Firewall may ask whether PC-MMX may use the network:
  allow it.
* **Linux** (x86_64 or ARM64, any distribution from about 2014 onwards):
  unpack `pcmmx-linux-x86_64.tar.gz` (or `-arm64`) and run `./pcmmx`. It
  works with X11 and Wayland (mouse capture needs X11 or XWayland). Sound
  uses ALSA (present on virtually every desktop, also with PulseAudio or
  PipeWire).

## What is emulated

| Component | Emulation |
|---|---|
| Processor | Pentium MMX (P55C) at 200 MHz: real, protected and virtual-8086 mode with the Pentium extensions, paging with 4 KB and 4 MB pages, FPU, MMX, time stamp counter, CPUID, CMPXCHG8B. Turbo off gives roughly 40 MHz |
| Memory | 64 MB by default (`memory_mb`, 16 - 256 MB) |
| Chipset | Intel 430TX/PIIX4 class: PCI bus, two 8259 interrupt controllers, 8254 timer, two 8237 DMA controllers, CMOS clock with battery-backed settings, ISA Plug and Play |
| Hard disk | 2 GB IDE with bus-master DMA (file `hdd-c.img`, which only takes the space that is really used on most systems) |
| Diskette | 3½" 1.44 MB (also 720 KB) |
| CD-ROM | ATAPI drive on the secondary IDE channel: ISO, CUE/BIN and CloneCD (CCD/IMG) images, CD audio, El Torito boot |
| Video | S3 ViRGE (PCI, 4 MB): VGA text and graphics, VESA (VBE 2.0) modes, linear frame buffer, hardware cursor, 2D engine (fills, blits, text, lines), DPMS stand-by. The 3D engine is not emulated |
| Sound | Plug and Play Sound Blaster 16 (DSP 4.05, 8- and 16-bit DMA, CT1745 mixer, OPL3 FM music, MPU-401 port) at A220 I5 D1 H5 P330, plus the PC speaker |
| Mouse | PS/2 mouse, plus a mouse driver for DOS built into the BIOS (INT 33h) |
| Network | NE2000-compatible PCI card (RTL8029), IRQ 10, connected to the internet through a built-in NAT router (on by default) |
| Ports | Two serial ports (COM1, COM2), one parallel port |
| Shared folder | A folder on your own computer, as a second hard disk named `host` |

The processor passes the complete test386.asm suite, over 8,000 floating
point test vectors and its own MMX tests.

## That 1990s feeling

* An Award-style BIOS start-up screen with a memory count up to the
  installed memory (65536 KB by default), a
  summary table and a list of PCI devices. Press **Del** for BIOS Setup.
* The monitor: an off-white 17" SVGA monitor with a power LED that turns
  orange in stand-by. 1024x768 is shown pixel for pixel; every other mode
  fills the picture like a real CRT does, with a short blank-and-jump on
  each mode switch.
* The picture tube (can be switched off): fine scanlines, slightly curved
  glass with a reflection, a shadow mask, a moment to warm up, a degauss
  thump when switched on, and a picture that collapses to a dot when
  switched off.
* The tower: red seven-segment display showing 200 (or 40 with turbo off),
  LEDs for power, turbo and hard disk (the hard disk LED flickers with real
  disk activity), turbo and reset buttons, a big power button, a CD-ROM
  drive with a tray that opens and closes, and a 3½" diskette drive.
* Disks run at the speed of the time (can be switched off): the diskette
  drive steps and hums, the hard disk spins up and chatters, the CD-ROM
  spins up and its tray motor whirrs.

## Controls

| What | How |
|---|---|
| Control panel | **F12** |
| Insert or eject a diskette | Click the diskette drive |
| Insert or eject a CD | Click the CD-ROM drive, or its small eject button |
| Power | Click the large button on the tower |
| Turbo (200 MHz / 40 MHz) | Click the TURBO button, or use the control panel |
| Reset (cold boot) | Click the RESET button |
| Warm boot | Ctrl+Alt+Del, or via the control panel |
| Monitor on/off | Click the monitor's power button |
| Release a captured mouse | **Ctrl+F12** |

The control panel (F12) has: insert or eject a diskette, a new blank
diskette, insert or eject a CD, network on/off, write the host folder now,
turbo, unlimited speed, CRT look, drive and fan sounds, volume, mouse
capture, Ctrl+Alt+Del, reset, power and quit. Use the arrow keys and Enter,
or click; Esc closes it.

You can resize the window; the proportions stay correct.

## The mouse

* **BeOS, Windows** and other systems that talk to the PS/2 mouse
  themselves: click in the picture and the mouse is captured: your pointer
  disappears and all movement goes to the PC. Press **Ctrl+F12** (or switch
  to another window) to release it.
* **DOS programs** that use the built-in mouse driver: as soon as your mouse
  is over the monitor's picture, it is the PC's mouse. You do not need to
  load MOUSE.COM. This driver can be switched off in BIOS Setup.

## BIOS Setup

Press **Del** during the memory count. Setup lets you set the date and time,
the diskette drive, see the IDE drives, choose the boot order (A: then C:,
C: then A:, CD-ROM first, ...), switch the built-in mouse driver, turbo and
quick POST on or off, and load the defaults. **F10** saves and restarts,
**Esc** leaves without saving. The settings are kept in `cmos.bin`.

## Where everything is

When you start PC-MMX, a window lists your PCs. Choose one and press
**Enter** (or double-click it) to open it, or choose **New PC** to make
another. The first time there is nothing to open yet, so you start with a
new PC.

A new PC needs a name and an amount of memory. It gets its own folder with
that name in your home folder, with its own hard disk and settings, for
example:

* Windows: `C:\Users\<you>\My BeOS`
* macOS: `/Users/<you>/My BeOS`
* Linux: `/home/<you>/My BeOS`

The name also appears in the window title.

You can have several PCs open at the same time: start PC-MMX again, or
choose **Open or set up another PC...** in the F12 menu. A PC that is
already open is marked in the list and cannot be opened a second time.

The list shows every folder in your home folder that contains a
`pcmmx.toml`. A PC you do not want any more disappears from the list when
you delete or move its folder.

The PC's folder contains:

* `pcmmx.toml`: the settings (see below).
* `hdd-c.img`: the hard disk (2 GB). Created empty, with one partition for
  BeOS.
* `cmos.bin`: the BIOS Setup settings.
* `pcmmx.lock`: an empty file that shows whether the PC is open.
* `HOST`: the shared folder (see below).
* `floppies` and `cdroms`: the default folders for diskette and CD images.

The PC used last is remembered in `current-pc.txt` in
`~/Library/Application Support/PC-MMX` (macOS), `%APPDATA%\PC-MMX`
(Windows) or `~/.config/pcmmx` (Linux). To use a different folder for one
start, set the environment variable `PCMMX_HOME`.

## Installing BeOS 5

BeOS is not included. You need your own BeOS 5 Professional CD as an image:
`.iso`, `.cue` with `.bin`, or `.ccd` with `.img` (choose the `.ccd` file and
keep the `.img` with the same name next to it). No boot diskette is needed.

1. Start PC-MMX, make a new PC and click the CD-ROM drive to insert the CD
   image. Click RESET. An empty PC starts from the CD by itself.
2. Read the licence and click **Agree**. The installer may tell you that
   it found no BeOS partition; that is because the disk is still empty.
3. In the Installer click **More Options**, then **Setup partitions...**.
4. Click the hard disk (the `ata` disk of 2 GB), then the menu **Setup >
   Initialize > BeOS > Be File System...** and click **Initialize**. Then
   choose **Mount** in the menu for the new disk and close the window.
5. Choose the new disk at "Onto:". In the list of optional items, **take the
   tick off "Japanese"** unless you want a Japanese keyboard layout.
6. Click **Begin**. The installation takes a few minutes. Answer **No** (do
   not install) when it asks about a boot manager.
7. Click **Quit**; the PC restarts from the hard disk. You can eject the CD.

Then, on the desktop (the Be menu is at the top right):

* **Picture**: Preferences > Screen: up to 1280x1024, 8 or 16 bits per pixel.
  The monitor shows 1024x768 pixel for pixel.
* **Keyboard**: if keys give the wrong characters, open Preferences >
  Keymap, choose **American** (or your own layout) and click **Use**.
* **Network**: Preferences > Network. The card is found by itself as "NE2000
  compatible PCI". Add it, choose **Obtain settings automatically** (DHCP)
  and click **Restart Networking**. NetPositive then opens web pages, but
  only plain `http://` ones: today's encryption is much newer than BeOS.
* **Sound** works by itself.
* **Switching off**: choose **Shut Down** in the Be menu and wait for the
  message that it is safe to turn off the PC, then click the power button.

64 MB is comfortable for BeOS; give the PC more (up to 256 MB) with
`memory_mb` in the settings.

### Other systems

PC-MMX is made for and tested with BeOS 5 Professional. It is still an
ordinary PC, but other systems have not been tested; for MS-DOS and Windows
3.1 and 95 its sister PC-5x86 is the better choice. A new hard disk has one BeOS partition; delete it with FDISK first if you want to install
something else.

## The network

The PC sits behind a small router of its own:

| | |
|---|---|
| PC address (via DHCP) | 10.0.2.15 |
| Gateway | 10.0.2.2 (this is also your own computer) |
| DNS server | 10.0.2.3 |
| Netmask | 255.255.255.0 |

Switch it on or off in the control panel (F12, "Network (NAT)"). Ping works
to every address (the answers are generated by PC-MMX when the address is
reachable). Incoming connections can be forwarded with `port_forward` in the
settings, for example `port_forward = ["tcp:2121:21"]` forwards port 2121 on
your computer to the FTP server in the PC.

## The shared folder

The `HOST` folder of the PC is a second hard disk named **host**. It appears
once the PC's own hard disk can boot, so that you cannot install onto it by
accident. In BeOS, right-click the desktop and choose **Mount > host**.

* Files and folders keep their long names in both directions.
* What the PC writes is written back to the folder on your computer: new and
  changed files, new folders and deletions. This happens as soon as nothing
  has been written for one second, via the control panel ("Write host folder
  now") and when quitting.
* A file on your computer is only deleted if the PC deletes it and it has not
  been changed on your computer since the start.
* Files you put in `HOST` while PC-MMX is running show up after a cold boot
  (reset button, or off and on).
* The disk is as large as its contents plus 64 MB of free space (at most
  2 GB). BeOS attributes cannot be stored on it; put programs in a `.zip`
  file to keep them.
* BeOS makes a `RECYCLED` folder on it for its Trash.
* To make it read-only, set `host_write_back = false`.

## Settings (`pcmmx.toml`)

| Setting | Meaning | Default |
|---|---|---|
| `name` | name of the PC (window title) | chosen at set-up |
| `hdd` | image of the hard disk | `hdd-c.img` |
| `floppy_a` | diskette at start-up | empty |
| `cdrom` | CD image at start-up | empty |
| `host_dir` | shared folder (empty = none) | `HOST` |
| `host_write_back` | write changes on the shared disk back | `true` |
| `network` | network (NAT) on | `true` |
| `port_forward` | incoming connections, e.g. `["tcp:8080:80"]` | `[]` |
| `mac_address` | the network card's address | `52:54:00:12:34:56` |
| `authentic_disk_speed` | disks as fast as the real ones | `true` |
| `memory_mb` | installed memory in MB, 16 - 256; takes effect at the next start | `64` |
| `turbo` | 200 MHz (off: about 40 MHz) | `true` |
| `unlimited_speed` | run as fast as your computer can | `false` |
| `drive_sounds` | fan and drive sounds | `true` |
| `volume` | volume 0.0 to 1.0 | `0.8` |
| `crt_effect` | scanlines and glass effect | `true` |
| `window_scale` | 2.0 = window twice as large | `1.0` |
| `floppy_dir`, `cdrom_dir` | start folders for the file dialogs | `floppies`, `cdroms` |

Paths are relative to the PC's folder unless they are absolute. The
settings and the chosen images are saved when you quit.

## Starting from the command line

```
pcmmx                          normal start
pcmmx game.img                 with game.img in drive A:
pcmmx beos.ccd                 with a CD in the CD-ROM drive
pcmmx --hdd other.img          a different hard disk image
pcmmx --host-dir ~/files       a different shared folder
pcmmx --no-host                without the shared folder
pcmmx --no-network             with the network off
pcmmx --boot a|c|cd            boot only from this drive
pcmmx --config file.toml       a different settings file
pcmmx --memory 128             128 MB of memory for this start
pcmmx --new-pc                 set up another PC
pcmmx --pc "My BeOS"         open this PC without asking
pcmmx --help                   all options
```

For testing there is a headless mode: `--headless --seconds N` runs without
a window, `--type "SECONDS:TEXT"` types text (`^` is Enter, `{esc}`,
`{ctrl+esc}`, `{alt+c}`, `{f8}`, `{down}` and the like are special keys), `--mouse
"SECONDS:DX,DY,BUTTONS"` moves the mouse, `--screenshot file.ppm`,
`--dump-text` and `--wav file.wav` save the result, `--interactive` takes
commands on standard input, `--fast` skips the
authentic disk delays and `--trace` prints diagnostics. The environment
variables `PCMMX_TRACE_INT10`, `_INT13`, `_INT33`, `_ROM`, `_NET`, `_FDC`,
`_IRQ`, `_FPU`, `_SB`, `_S3D` and `_COM` print more; `PCMMX_SHOTS=prefix:from:every`
saves a screenshot every few seconds of emulated time, `PCMMX_TRACE_IO=SECONDS`
prints all port I/O from that moment and `PCMMX_CLOCK=UNIX_SECONDS` fixes the
real-time clock so that runs repeat exactly. At the end of a headless run
`PCMMX_DUMP_RAM=file` and `PCMMX_DUMP_VRAM=file` save memory and
`PCMMX_DUMP_REGS=1` prints the video registers.

## Building it yourself (not needed)

You need Rust (https://rustup.rs). Then:

```
cargo build --release
```

The program is then in `target/release/pcmmx` (Windows:
`target\release\pcmmx.exe`).

* **Windows**: installing Rust with rustup is enough (choose the default
  MSVC toolchain with the Visual Studio Build Tools).
* **macOS**: first install the Xcode command line tools
  (`xcode-select --install`).
* **Linux** (Debian/Ubuntu):
  `sudo apt install build-essential pkg-config libasound2-dev libx11-dev libxkbcommon-dev libwayland-dev`

Building without window and sound (for tests):
`cargo build --release --no-default-features`.

The only external libraries are minifb (window, a patched copy in
`vendor/minifb`), rfd (file dialogs) and cpal (sound).
`.github/workflows/build.yml` builds the program for all three systems.

## Known limitations

* The 3D engine of the video card is not emulated. BeOS 5 draws OpenGL with
  the processor, so 3D programs work, slowly.
* BeOS offers this card 8 and 16 bits per pixel, not 32.
* One processor only.
* No synthesiser behind the MPU-401 MIDI port.
* The CD-ROM drive reads only; it cannot burn.
* The network has no IPv6.
* Speed: the processor is an interpreter. If your computer cannot keep up
  with a busy Pentium, the emulated processor gets somewhat slower, but the
  clock and sound keep their normal pace.

## Contributing

PC-MMX is open source and contributions are welcome: bug reports, code and
documentation. Read `CONTRIBUTING.md` first. All changes go through a pull
request to the `main` branch at https://github.com/adalmolen/PentiumMMX.

## Licenses

* This emulator: Copyright (C) 2026 The PC-MMX authors. Licensed under the
  GNU General Public License v3.0 (GPL-3.0), see `LICENSE`. It comes without
  any warranty. The source code is at https://github.com/adalmolen/PentiumMMX.
* Video card fonts: from SeaBIOS (vgasrc/vgafonts.c, LGPL), originally based
  on the fntcol16 collection by Joseph Gil.
* Libraries: see `THIRD_PARTY.md`.
* All product names mentioned (Pentium, MMX, Intel, BeOS, Be, S3, ViRGE, Sound Blaster,
  Creative, NE2000, Microsoft, MS-DOS, Windows and others) are trademarks of
  their respective owners. The PC-MMX is a fictional machine; this is an
  independent, non-commercial hobby project not affiliated with any of
  them.
