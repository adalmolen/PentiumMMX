; Master boot record of a new hard disk image (src/mbr.bin):
;   nasm -f bin tools/mbr.asm -o src/mbr.bin
; Moves itself out of the way and starts the active partition. The partition
; table is filled in by Disk::create_partitioned.
        org 600h
        cli
        xor ax, ax
        mov ss, ax
        mov sp, 7C00h
        mov ds, ax
        mov es, ax
        sti
        cld
        mov si, 7C00h
        mov di, 600h
        mov cx, 100h
        rep movsw
        jmp 0:start
start:  mov si, 7BEh
        mov cx, 4
.next:  test byte [si], 80h
        jnz found
        add si, 10h
        loop .next
        mov si, none
fail:   lodsb
        or al, al
        jz .stop
        mov ah, 0Eh
        mov bx, 7
        int 10h
        jmp fail
.stop:  int 18h
.halt:  hlt
        jmp .halt
found:  mov dl, 80h
        mov dh, [si+1]
        mov cx, [si+2]
        mov bx, 7C00h
        mov ax, 201h
        int 13h
        mov si, error
        jc fail
        cmp word [7DFEh], 0AA55h
        mov si, system
        jne fail
        mov si, 7BEh            ; the partition's entry for its boot sector
.again: test byte [si], 80h
        jnz .go
        add si, 10h
        jmp .again
.go:    mov dl, 80h
        jmp 0:7C00h
none:   db 13, 10, "No active partition", 13, 10, 0
error:  db 13, 10, "Disk read error", 13, 10, 0
system: db 13, 10, "No operating system on the hard disk", 13, 10, 0
        times 510-($-$$) db 0
        dw 0AA55h
