; Lo del anfitrión en los ejecutables de Windows ARM64 de `compilador/arm64.rau`. Se ensambla con armasm64 y sus bytes
; van en `arm64.rau` (ver `herramientas/sistema-windows.mjs --arm64`).
;
; `llamada` imita `svc #0` de Linux ARM64 con las funciones de kernel32.dll: el número en x8 (los de Linux ARM64) y los
; argumentos en x0…x5; devuelve en x0 (un negativo si falla) y, como `svc`, no cambia ningún otro registro. Así el
; resto del código máquina es el mismo que en Linux: donde allí hay `svc #0`, aquí hay `bl llamada` (4 bytes los dos).
; Sabe: read (63), write (64), openat (56), close (57), newfstatat (79, solo el tipo: st_mode en el byte 16), lseek
; (62), mmap (222, solo reserva), mprotect (226: aquí confirma memoria ya reservada), exit y exit_group (93, 94) y
; clock_gettime (113).
;
; Detrás van las funciones del anfitrión que llama el código traducido, con la convención de `arm64.rau` (argumentos
; en x0…x7, resultado en x0; pueden cambiar x0…x17 y d0…d7, d16…d31): escribir, ahora, crecer, copiar, llenar,
; iniciar y sistema. `sistema` pide memoria al runtime (`rau_wasm_reservar`) con un salto que pone `arm64.rau`: la
; última instrucción (`DCD 0x14000000`, `b .`).
;
; Nada va en direcciones fijas (el código no depende de dónde se cargue): todo se alcanza desde x26, que apunta a
; BASE (400000h en la imagen: lo pone el arranque). Desde ahí, la IAT de kernel32.dll en BASE - EF30h (8 bytes por
; función, en el orden de `funciones_windows`), el búfer de la consola en BASE - E000h y el número de páginas de la
; memoria en BASE + 78h. La memoria de WebAssembly empieza en x28.

IAT_GetStdHandle                    EQU 0x3F10D0
IAT_ReadFile                        EQU 0x3F10D8
IAT_WriteFile                       EQU 0x3F10E0
IAT_CreateFileW                     EQU 0x3F10E8
IAT_CloseHandle                     EQU 0x3F10F0
IAT_GetFileAttributesW              EQU 0x3F10F8
IAT_SetFilePointerEx                EQU 0x3F1100
IAT_VirtualAlloc                    EQU 0x3F1108
IAT_ExitProcess                     EQU 0x3F1110
IAT_GetSystemTimePreciseAsFileTime  EQU 0x3F1118
IAT_MultiByteToWideChar             EQU 0x3F1120
IAT_WideCharToMultiByte             EQU 0x3F1128
IAT_GetConsoleMode                  EQU 0x3F1130
IAT_WriteConsoleW                   EQU 0x3F1138
IAT_ReadConsoleW                    EQU 0x3F1140
IAT_GetLastError                    EQU 0x3F1148
CONS_POS                            EQU 0x3F2000
CONS_BUF                            EQU 0x3F2010
DIR_PAGINAS                         EQU 0x400078

; Marco de `llamada`: [sp] los registros guardados (x1…x17, x19…x24, d0…d7, d16…d31), [sp+448] lo que devuelven las
; funciones (4 bytes), [sp+456] 8 bytes, [sp+464] el modo de la consola, [sp+472] el manejador, [sp+480] el total,
; [sp+512] un búfer de 16 KiB.
MARCO                               EQU 16896

BASE                                EQU 0x400000

    ; Llama a una función de kernel32.dll (su entrada de la IAT está antes de BASE).
    MACRO
    LLAMAR $iat
    sub x16, x26, #((BASE - $iat) :SHR: 12), lsl #12
    sub x16, x16, #((BASE - $iat) :AND: 0xFFF)
    ldr x16, [x16]
    blr x16
    MEND

    ; $r = la dirección $v (antes o después de BASE, a menos de 64 KiB).
    MACRO
    DIRECCION $r, $v
    IF $v < BASE
    sub $r, x26, #((BASE - $v) :SHR: 12), lsl #12
    sub $r, $r, #((BASE - $v) :AND: 0xFFF)
    ELSE
    add $r, x26, #(($v - BASE) :SHR: 12), lsl #12
    add $r, $r, #(($v - BASE) :AND: 0xFFF)
    ENDIF
    MEND

    AREA |.text|, CODE, READONLY, ALIGN=4
    EXPORT llamada
    EXPORT escribir
    EXPORT ahora
    EXPORT crecer
    EXPORT copiar
    EXPORT llenar
    EXPORT iniciar
    EXPORT sistema

llamada
    stp x29, x30, [sp, #-16]!
    mov x29, sp
    sub sp, sp, #4, lsl #12
    sub sp, sp, #(MARCO - 16384)
    stp x1, x2, [sp, #0]
    stp x3, x4, [sp, #16]
    stp x5, x6, [sp, #32]
    stp x7, x8, [sp, #48]
    stp x9, x10, [sp, #64]
    stp x11, x12, [sp, #80]
    stp x13, x14, [sp, #96]
    stp x15, x16, [sp, #112]
    stp x17, x19, [sp, #128]
    stp x20, x21, [sp, #144]
    stp x22, x23, [sp, #160]
    str x24, [sp, #176]
    stp d0, d1, [sp, #192]
    stp d2, d3, [sp, #208]
    stp d4, d5, [sp, #224]
    stp d6, d7, [sp, #240]
    stp d16, d17, [sp, #256]
    stp d18, d19, [sp, #272]
    stp d20, d21, [sp, #288]
    stp d22, d23, [sp, #304]
    stp d24, d25, [sp, #320]
    stp d26, d27, [sp, #336]
    stp d28, d29, [sp, #352]
    stp d30, d31, [sp, #368]
    cmp x8, #64
    b.eq w_write
    cmp x8, #63
    b.eq w_read
    cmp x8, #56
    b.eq w_openat
    cmp x8, #57
    b.eq w_close
    cmp x8, #79
    b.eq w_stat
    cmp x8, #62
    b.eq w_lseek
    cmp x8, #222
    b.eq w_mmap
    cmp x8, #226
    b.eq w_confirmar
    cmp x8, #93
    b.eq w_exit
    cmp x8, #94
    b.eq w_exit
    cmp x8, #113
    b.eq w_reloj
    mov x0, #-38
w_fin
    ldp x1, x2, [sp, #0]
    ldp x3, x4, [sp, #16]
    ldp x5, x6, [sp, #32]
    ldp x7, x8, [sp, #48]
    ldp x9, x10, [sp, #64]
    ldp x11, x12, [sp, #80]
    ldp x13, x14, [sp, #96]
    ldp x15, x16, [sp, #112]
    ldp x17, x19, [sp, #128]
    ldp x20, x21, [sp, #144]
    ldp x22, x23, [sp, #160]
    ldr x24, [sp, #176]
    ldp d0, d1, [sp, #192]
    ldp d2, d3, [sp, #208]
    ldp d4, d5, [sp, #224]
    ldp d6, d7, [sp, #240]
    ldp d16, d17, [sp, #256]
    ldp d18, d19, [sp, #272]
    ldp d20, d21, [sp, #288]
    ldp d22, d23, [sp, #304]
    ldp d24, d25, [sp, #320]
    ldp d26, d27, [sp, #336]
    ldp d28, d29, [sp, #352]
    ldp d30, d31, [sp, #368]
    mov sp, x29
    ldp x29, x30, [sp], #16
    ret
w_mal
    mov x0, #-1
    b w_fin
w_cero
    mov x0, #0
    b w_fin

; El manejador de un descriptor (x0): 0, 1 y 2 son la entrada, la salida y la de errores; los demás ya lo son.
manija
    cmp x0, #2
    b.hi m_fin
    stp x29, x30, [sp, #-16]!
    mov x1, #-10
    sub x0, x1, x0
    LLAMAR IAT_GetStdHandle
    ldp x29, x30, [sp], #16
m_fin
    ret

; write(fd, datos, n). A la consola, en UTF-16; a lo demás, los bytes tal cual.
w_write
    mov x19, x1
    mov x20, x2
    bl manija
    mov x21, x0
    add x1, sp, #464
    LLAMAR IAT_GetConsoleMode
    cbnz w0, w_consola
    mov x0, x21
    mov x1, x19
    mov w2, w20
    add x3, sp, #448
    mov x4, #0
    LLAMAR IAT_WriteFile
    cbz w0, w_mal
    ldr w0, [sp, #448]
    b w_fin
w_consola
    str x20, [sp, #480]
wc_otra
    cbz x20, wc_fin
    ; De 8000 bytes en 8000, sin partir un carácter: el trozo no acaba justo antes de un byte de continuación.
    mov x22, x20
    mov x23, #8000
    cmp x22, x23
    b.ls wc_trozo
    mov x22, #8000
wc_atras
    ldrb w23, [x19, x22]
    and w23, w23, #0xC0
    cmp w23, #0x80
    b.ne wc_trozo
    subs x22, x22, #1
    b.ne wc_atras
    mov x22, #8000
wc_trozo
    mov w0, #65001
    mov w1, #0
    mov x2, x19
    mov w3, w22
    add x4, sp, #512
    mov w5, #8192
    LLAMAR IAT_MultiByteToWideChar
    mov w2, w0
    mov x0, x21
    add x1, sp, #512
    add x3, sp, #448
    mov x4, #0
    LLAMAR IAT_WriteConsoleW
    cbz w0, w_mal
    add x19, x19, x22
    sub x20, x20, x22
    b wc_otra
wc_fin
    ldr x0, [sp, #480]
    b w_fin

; read(fd, destino, n). De la entrada se quitan los `\r`; de la consola se lee una línea entera en UTF-16 y se va dando
; en UTF-8.
w_read
    mov x19, x1
    mov x20, x2
    mov x24, x0
    bl manija
    mov x21, x0
    cbnz x24, r_archivo
    add x1, sp, #464
    LLAMAR IAT_GetConsoleMode
    cbnz w0, r_consola
r_archivo
    mov x0, x21
    mov x1, x19
    mov w2, w20
    add x3, sp, #448
    mov x4, #0
    LLAMAR IAT_ReadFile
    cbnz w0, r_leido
    ; ERROR_BROKEN_PIPE: el otro lado cerró la tubería, que es el final de la entrada.
    LLAMAR IAT_GetLastError
    cmp w0, #109
    b.eq w_cero
    b w_mal
r_leido
    ldr w0, [sp, #448]
    cbnz x24, w_fin
    cbz w0, w_fin
    mov x1, #0
    mov x2, #0
r_quitar
    ldrb w3, [x19, x1]
    cmp w3, #13
    b.eq r_salta
    strb w3, [x19, x2]
    add x2, x2, #1
r_salta
    add x1, x1, #1
    cmp x1, x0
    b.lo r_quitar
    cbz x2, r_archivo
    mov x0, x2
    b w_fin
r_consola
    DIRECCION x22, CONS_POS
    ldp x0, x1, [x22]
    cmp x0, x1
    b.lo rc_servir
rc_llenar
    mov x0, x21
    add x1, sp, #512
    mov w2, #4096
    add x3, sp, #448
    mov x4, #0
    LLAMAR IAT_ReadConsoleW
    cbz w0, w_cero
    ldr w3, [sp, #448]
    cbz w3, w_cero
    ; Ctrl+Z al principio de la línea: el final de la entrada.
    ldrh w1, [sp, #512]
    cmp w1, #26
    b.eq w_cero
    mov w0, #65001
    mov w1, #0
    add x2, sp, #512
    DIRECCION x4, CONS_BUF
    mov w5, #16384
    mov x6, #0
    mov x7, #0
    LLAMAR IAT_WideCharToMultiByte
    DIRECCION x22, CONS_POS
    DIRECCION x4, CONS_BUF
    mov x1, #0
    mov x2, #0
rc_quitar
    cmp x1, x0
    b.hs rc_listo
    ldrb w3, [x4, x1]
    add x1, x1, #1
    cmp w3, #13
    b.eq rc_quitar
    strb w3, [x4, x2]
    add x2, x2, #1
    b rc_quitar
rc_listo
    stp xzr, x2, [x22]
    cbz x2, rc_llenar
    mov x0, #0
    mov x1, x2
rc_servir
    ; x0 = posición, x1 = largo: se dan min(n, largo - posición).
    sub x2, x1, x0
    cmp x2, x20
    csel x2, x2, x20, ls
    DIRECCION x4, CONS_BUF
    add x4, x4, x0
    add x0, x0, x2
    str x0, [x22]
    mov x3, #0
rc_copiar
    cmp x3, x2
    b.hs rc_hecho
    ldrb w5, [x4, x3]
    strb w5, [x19, x3]
    add x3, x3, #1
    b rc_copiar
rc_hecho
    mov x0, x2
    b w_fin

; La ruta (UTF-8, acabada en 0) que hay en x19, a UTF-16 en [sp+512]; si no se puede, a w_mal.
ancha
    stp x29, x30, [sp, #-16]!
    mov w0, #65001
    mov w1, #0
    mov x2, x19
    mov w3, #-1
    add x4, sp, #(512 + 16)
    mov w5, #8192
    LLAMAR IAT_MultiByteToWideChar
    ldp x29, x30, [sp], #16
    ret

; openat(_, ruta, modo, _): 0 leer, 577 escribir (vaciándolo), 1089 añadir al final.
w_openat
    mov x19, x1
    mov x20, x2
    bl ancha
    cbz w0, w_mal
    mov w1, #0x80000000
    mov w4, #3
    cbz w20, o_abrir
    mov w1, #0x40000000
    mov w4, #2
    tbz w20, #10, o_abrir
    movz w1, #0x0004
    movk w1, #0x0010, lsl #16
    mov w4, #4
o_abrir
    add x0, sp, #512
    mov w2, #7
    mov x3, #0
    mov w5, #0x80
    mov x6, #0
    LLAMAR IAT_CreateFileW
    cmn x0, #1
    b.eq w_mal
    b w_fin

w_close
    LLAMAR IAT_CloseHandle
    b w_cero

; newfstatat(_, ruta, st, _): solo el tipo (st_mode, en el byte 16): archivo o carpeta.
w_stat
    mov x19, x1
    mov x20, x2
    bl ancha
    cbz w0, w_mal
    add x0, sp, #512
    LLAMAR IAT_GetFileAttributesW
    cmn w0, #1
    b.eq st_no
    mov w1, #0x8000
    tst w0, #0x10
    b.eq st_poner
    mov w1, #0x4000
st_poner
    str w1, [x20, #16]
    b w_cero
st_no
    mov x0, #-2
    b w_fin

; lseek(fd, desplazamiento, desde)
w_lseek
    mov x3, x2
    add x2, sp, #456
    LLAMAR IAT_SetFilePointerEx
    cbz w0, w_mal
    ldr x0, [sp, #456]
    b w_fin

; mmap(_, n, …): solo se reservan las direcciones (MEM_RESERVE).
w_mmap
    mov x0, #0
    mov w2, #0x2000
    mov w3, #4
    LLAMAR IAT_VirtualAlloc
    cbz x0, w_mal
    b w_fin

; mprotect(dirección, n, …): aquí confirma esas páginas de la reserva (MEM_COMMIT).
w_confirmar
    cbz x1, w_cero
    mov w2, #0x1000
    mov w3, #4
    LLAMAR IAT_VirtualAlloc
    cbz x0, w_mal
    b w_cero

w_exit
    LLAMAR IAT_ExitProcess

; clock_gettime(_, ts): segundos y nanosegundos desde 1970 (FILETIME cuenta de 100 en 100 ns desde 1601).
w_reloj
    mov x19, x1
    add x0, sp, #456
    LLAMAR IAT_GetSystemTimePreciseAsFileTime
    ldr x0, [sp, #456]
    movz x1, #0x8000
    movk x1, #0xD53E, lsl #16
    movk x1, #0xB1DE, lsl #32
    movk x1, #0x019D, lsl #48
    sub x0, x0, x1
    movz x1, #0x9680
    movk x1, #0x98, lsl #16
    udiv x2, x0, x1
    msub x3, x2, x1, x0
    mov x1, #100
    mul x3, x3, x1
    stp x2, x3, [x19]
    b w_cero

; ---------- Las funciones del anfitrión (convención de arm64.rau) ----------

; escribir(dirección, largo): write(1, x28 + dirección, largo)
escribir
    stp x29, x30, [sp, #-16]!
    mov x2, x1
    add x1, x28, w0, uxtw
    mov x0, #1
    mov x8, #64
    bl llamada
    ldp x29, x30, [sp], #16
    ret

; ahora(): clock_gettime(0, ts); segundos + nanosegundos / 1e9, como bits en x0
ahora
    stp x29, x30, [sp, #-32]!
    mov x0, #0
    add x1, sp, #16
    mov x8, #113
    bl llamada
    ldp x0, x1, [sp, #16]
    scvtf d0, x0
    scvtf d1, x1
    movz x2, #0xCD65, lsl #32
    movk x2, #0x41CD, lsl #48
    fmov d2, x2
    fdiv d1, d1, d2
    fadd d0, d0, d1
    fmov x0, d0
    ldp x29, x30, [sp], #32
    ret

; memory.grow(páginas): confirma las nuevas, las apunta y devuelve las que había, o -1 (de 32 bits) si pasan de 65536
crecer
    stp x29, x30, [sp, #-32]!
    DIRECCION x9, DIR_PAGINAS
    ldr x10, [x9]
    add x11, x10, x0
    cmp x11, #16, lsl #12
    b.hi cr_mal
    stp x10, x11, [sp, #16]
    add x0, x28, x10, lsl #16
    sub x1, x11, x10
    lsl x1, x1, #16
    mov x8, #226
    bl llamada
    cbnz x0, cr_mal
    ldp x10, x11, [sp, #16]
    DIRECCION x9, DIR_PAGINAS
    str x11, [x9]
    mov x0, x10
    ldp x29, x30, [sp], #32
    ret
cr_mal
    mov x0, #0xFFFFFFFF
    ldp x29, x30, [sp], #32
    ret

; memory.copy(destino, origen, n): hacia atrás si el destino va después (por si se pisan); si no, de 8 en 8 bytes y lo
; que sobre byte a byte.
copiar
    add x0, x28, w0, uxtw
    add x1, x28, w1, uxtw
    cmp x0, x1
    b.hi cp_atras
cp_ocho
    cmp x2, #8
    b.lo cp_uno
    ldr x3, [x1], #8
    str x3, [x0], #8
    sub x2, x2, #8
    b cp_ocho
cp_uno
    cbz x2, cp_fin
    ldrb w3, [x1], #1
    strb w3, [x0], #1
    sub x2, x2, #1
    b cp_uno
cp_atras
    cbz x2, cp_fin
    sub x2, x2, #1
    ldrb w3, [x1, x2]
    strb w3, [x0, x2]
    b cp_atras
cp_fin
    ret

; memory.fill(destino, byte, n)
llenar
    add x0, x28, w0, uxtw
ll_otro
    cbz x2, ll_fin
    strb w1, [x0], #1
    sub x2, x2, #1
    b ll_otro
ll_fin
    ret

; memory.init(destino, desde, n, dónde está el segmento: desde BASE)
iniciar
    add x0, x28, w0, uxtw
    add x1, x3, x1
    add x1, x1, x26
in_otro
    cbz x2, in_fin
    ldrb w3, [x1], #1
    strb w3, [x0], #1
    sub x2, x2, #1
    b in_otro
in_fin
    ret

; ---------- __rau_sistema(op, ruta, n_ruta, datos, n_datos): archivos y entrada ----------
; Como `herramientas/sistema_linux_x64.s`, con las llamadas de Linux ARM64. [sp] x19…x24, [sp+64] la ruta (acabada en
; 0), [sp+4176] el `stat`.
sistema
    stp x29, x30, [sp, #-16]!
    mov x29, sp
    sub sp, sp, #1, lsl #12
    sub sp, sp, #256
    stp x19, x20, [sp, #0]
    stp x21, x22, [sp, #16]
    stp x23, x24, [sp, #32]
    mov x19, x0
    mov x20, x3
    mov x21, x4
    cmp x2, #4000
    b.hi s_fallo
    add x1, x28, w1, uxtw
    mov x3, #0
s_ruta
    cmp x3, x2
    b.hs s_ruta_fin
    ldrb w4, [x1, x3]
    add x5, sp, #64
    strb w4, [x5, x3]
    add x3, x3, #1
    b s_ruta
s_ruta_fin
    add x5, sp, #64
    strb wzr, [x5, x3]
    cmp x19, #0
    b.eq s_leer_archivo
    cmp x19, #1
    b.eq s_escribir
    cmp x19, #2
    b.eq s_agregar
    cmp x19, #3
    b.eq s_existe
    cmp x19, #4
    b.eq s_leer_linea
s_fallo
    mov x0, #-1
s_fin
    ldp x19, x20, [sp, #0]
    ldp x21, x22, [sp, #16]
    ldp x23, x24, [sp, #32]
    mov sp, x29
    ldp x29, x30, [sp], #16
    ret
s_escribir
    mov x2, #577
    b s_abrir_escribir
s_agregar
    mov x2, #1089
s_abrir_escribir
    mov x0, #-100
    add x1, sp, #64
    mov x3, #420
    mov x8, #56
    bl llamada
    tbnz x0, #63, s_fallo
    mov x22, x0
    add x23, x28, w20, uxtw
    mov x24, x21
s_bucle_w
    cbz x24, s_cerrar_bien
    mov x0, x22
    mov x1, x23
    mov x2, x24
    mov x8, #64
    bl llamada
    cmp x0, #0
    b.le s_cerrar_mal
    add x23, x23, x0
    sub x24, x24, x0
    b s_bucle_w
s_cerrar_bien
    mov x0, x22
    mov x8, #57
    bl llamada
    mov x0, #0
    b s_fin
s_cerrar_mal
    mov x0, x22
    mov x8, #57
    bl llamada
    b s_fallo
s_existe
    mov x0, #-100
    add x1, sp, #64
    add x2, sp, #1, lsl #12
    add x2, x2, #80
    mov x3, #0
    mov x8, #79
    bl llamada
    cbnz x0, s_no_existe
    ldr w0, [sp, #(4176 + 16)]
    and w0, w0, #0xF000
    cmp w0, #8, lsl #12
    b.ne s_no_existe
    mov x0, #1
    b s_fin
s_no_existe
    mov x0, #0
    b s_fin
s_leer_archivo
    mov x0, #-100
    add x1, sp, #64
    mov x2, #0
    mov x3, #0
    mov x8, #56
    bl llamada
    tbnz x0, #63, s_fallo
    mov x22, x0
    mov x1, #0
    mov x2, #2
    mov x8, #62
    bl llamada
    tbnz x0, #63, s_cerrar_mal
    mov x24, x0
    mov x0, x22
    mov x1, #0
    mov x2, #0
    mov x8, #62
    bl llamada
    cbz x24, s_cerrar_vacio
    mov x0, x24
    bl pedir
    mov x21, x0
    add x23, x28, w0, uxtw
    mov x20, x24
s_bucle_r
    cbz x20, s_leido
    mov x0, x22
    mov x1, x23
    mov x2, x20
    mov x8, #63
    bl llamada
    cmp x0, #0
    b.le s_cerrar_mal
    add x23, x23, x0
    sub x20, x20, x0
    b s_bucle_r
s_leido
    mov x0, x22
    mov x8, #57
    bl llamada
    orr x0, x24, x21, lsl #32
    b s_fin
s_cerrar_vacio
    mov x0, x22
    mov x8, #57
    bl llamada
    mov x0, #0
    b s_fin
s_leer_linea
    mov x24, #0
s_bucle_l
    cmp x24, #4095
    b.hs s_linea
    mov x0, #0
    add x1, sp, #64
    add x1, x1, x24
    mov x2, #1
    mov x8, #63
    bl llamada
    cmp x0, #1
    b.ne s_fin_entrada
    add x1, sp, #64
    ldrb w0, [x1, x24]
    add x24, x24, #1
    cmp w0, #10
    b.eq s_linea
    b s_bucle_l
s_fin_entrada
    cbz x24, s_fallo
s_linea
    mov x0, x24
    bl pedir
    mov x21, x0
    add x23, x28, w0, uxtw
    add x1, sp, #64
    mov x3, #0
s_copiar_l
    cmp x3, x24
    b.hs s_copiado
    ldrb w4, [x1, x3]
    strb w4, [x23, x3]
    add x3, x3, #1
    b s_copiar_l
s_copiado
    orr x0, x24, x21, lsl #32
    b s_fin
; Pide x0 bytes al runtime: `arm64.rau` cambia esta instrucción por un salto a `rau_wasm_reservar`.
pedir
    DCD 0x14000000

    END
