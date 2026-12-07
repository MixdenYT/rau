; Lo del anfitrión en los ejecutables de Windows (x64) de `compilador/nativo.rau`. Se ensambla con ml64 y sus bytes
; van en `sistema_windows` de `nativo.rau` (ver `herramientas/sistema-windows.mjs`).
;
; `llamada` imita la instrucción `syscall` de Linux con las funciones de kernel32.dll: recibe el número en eax y los
; argumentos en rdi, rsi, rdx; devuelve en rax (un negativo si falla) y, como `syscall`, solo cambia rax, rcx y r11.
; Así el resto del código máquina es el mismo que en Linux: donde allí hay `syscall`, aquí hay `call llamada`.
; Sabe: read (0), write (1), open (2), close (3), stat (4), lseek (8), mkdir (83), unlink (87), mmap (9, solo reserva), 10 (no es mprotect:
; confirma memoria ya reservada, que Windows no da hasta que se pide), exit (60), clock_gettime (228) y 500 (no existe
; en Linux: la línea de órdenes del proceso en UTF-8).
;
; Detrás va `sistema`: `herramientas/sistema_linux_x64.s` con `call llamada` en vez de `syscall`. Acaba en `push r13`:
; la llamada a `rau_wasm_reservar` y el `ret` los pone `nativo.rau`.
;
; Las direcciones son fijas: el ejecutable se carga en 3F0000h y la tabla de importaciones (IAT) de kernel32.dll
; empieza en 3F10D0h, una entrada de 8 bytes por función, en este orden. La entrada de la consola se guarda en un
; búfer en 3F2000h (en la misma sección, sin datos en el archivo).
IAT_GetStdHandle                    EQU 3F10D0h
IAT_ReadFile                        EQU 3F10D8h
IAT_WriteFile                       EQU 3F10E0h
IAT_CreateFileW                     EQU 3F10E8h
IAT_CloseHandle                     EQU 3F10F0h
IAT_GetFileAttributesW              EQU 3F10F8h
IAT_SetFilePointerEx                EQU 3F1100h
IAT_VirtualAlloc                    EQU 3F1108h
IAT_ExitProcess                     EQU 3F1110h
IAT_GetSystemTimePreciseAsFileTime  EQU 3F1118h
IAT_MultiByteToWideChar             EQU 3F1120h
IAT_WideCharToMultiByte             EQU 3F1128h
IAT_GetConsoleMode                  EQU 3F1130h
IAT_WriteConsoleW                   EQU 3F1138h
IAT_ReadConsoleW                    EQU 3F1140h
IAT_GetLastError                    EQU 3F1148h
IAT_CreateDirectoryW                EQU 3F1150h
CONS_POS                            EQU 3F2000h
CONS_BUF                            EQU 3F2010h
CONS_CAP                            EQU 16384

LLAMAR MACRO dir
    mov rax, dir
    call qword ptr [rax]
ENDM

; La ruta (UTF-8, acabada en 0) que hay en rdi, a UTF-16 en el búfer [rsp+128].
ANCHA MACRO
    mov ecx, 65001
    xor edx, edx
    mov r8, rdi
    mov r9, -1
    lea rax, [rsp+128]
    mov [rsp+32], rax
    mov qword ptr [rsp+40], 8192
    LLAMAR IAT_MultiByteToWideChar
    test eax, eax
    jz w_mal
ENDM

PUBLIC sistema

.code
todo PROC
llamada:
    push rbp
    mov rbp, rsp
    push rdx
    push rsi
    push rdi
    push r8
    push r9
    push r10
    push rbx
    push r12
    sub rsp, 96
    movdqu xmmword ptr [rbp-160], xmm0
    movdqu xmmword ptr [rbp-144], xmm1
    movdqu xmmword ptr [rbp-128], xmm2
    movdqu xmmword ptr [rbp-112], xmm3
    movdqu xmmword ptr [rbp-96], xmm4
    movdqu xmmword ptr [rbp-80], xmm5
    ; Huecos: [rsp] los 32 bytes de Windows, [rsp+32..56] argumentos 5 a 8, [rsp+64] y [rsp+72] lo que devuelven,
    ; [rsp+80] el modo de la consola, [rsp+96] el manejador, [rsp+104] el total, [rsp+128] un búfer de 16 KiB.
    sub rsp, 16512
    and rsp, -16
    cmp eax, 1
    je w_write
    cmp eax, 0
    je w_read
    cmp eax, 2
    je w_open
    cmp eax, 3
    je w_close
    cmp eax, 4
    je w_stat
    cmp eax, 8
    je w_lseek
    cmp eax, 9
    je w_mmap
    cmp eax, 10
    je w_confirmar
    cmp eax, 60
    je w_exit
    cmp eax, 228
    je w_reloj
    cmp eax, 500
    je w_ordenes
    cmp eax, 83
    je w_mkdir
    cmp eax, 87
    je w_unlink
    mov rax, -38
w_fin:
    movdqu xmm0, xmmword ptr [rbp-160]
    movdqu xmm1, xmmword ptr [rbp-144]
    movdqu xmm2, xmmword ptr [rbp-128]
    movdqu xmm3, xmmword ptr [rbp-112]
    movdqu xmm4, xmmword ptr [rbp-96]
    movdqu xmm5, xmmword ptr [rbp-80]
    lea rsp, [rbp-64]
    pop r12
    pop rbx
    pop r10
    pop r9
    pop r8
    pop rdi
    pop rsi
    pop rdx
    pop rbp
    ret
w_mal:
    mov rax, -1
    jmp w_fin
w_cero:
    xor eax, eax
    jmp w_fin

; write(fd, datos, n). A la consola, en UTF-16 (si no, los acentos salen mal); a lo demás, los bytes tal cual.
w_write:
    mov rbx, rdx
    mov rcx, rdi
    call manija
    mov [rsp+96], rax
    mov rcx, rax
    lea rdx, [rsp+80]
    LLAMAR IAT_GetConsoleMode
    test eax, eax
    jnz w_consola
    mov rcx, [rsp+96]
    mov rdx, rsi
    mov r8, rbx
    lea r9, [rsp+64]
    mov qword ptr [rsp+32], 0
    LLAMAR IAT_WriteFile
    test eax, eax
    jz w_mal
    mov eax, dword ptr [rsp+64]
    jmp w_fin
w_consola:
    mov [rsp+104], rbx
wc_otra:
    test rbx, rbx
    jz wc_fin
    ; De 8000 bytes en 8000, sin partir un carácter: el trozo no acaba justo antes de un byte de continuación.
    mov r12, rbx
    cmp r12, 8000
    jbe wc_trozo
    mov r12, 8000
wc_atras:
    movzx eax, byte ptr [rsi+r12]
    and eax, 0C0h
    cmp eax, 80h
    jne wc_trozo
    dec r12
    jnz wc_atras
    mov r12, 8000
wc_trozo:
    mov ecx, 65001
    xor edx, edx
    mov r8, rsi
    mov r9, r12
    lea rax, [rsp+128]
    mov [rsp+32], rax
    mov qword ptr [rsp+40], 8192
    LLAMAR IAT_MultiByteToWideChar
    mov rcx, [rsp+96]
    lea rdx, [rsp+128]
    mov r8d, eax
    lea r9, [rsp+64]
    mov qword ptr [rsp+32], 0
    LLAMAR IAT_WriteConsoleW
    test eax, eax
    jz w_mal
    add rsi, r12
    sub rbx, r12
    jmp wc_otra
wc_fin:
    mov rax, [rsp+104]
    jmp w_fin

; read(fd, destino, n). De la entrada se quitan los `\r` (los finales de línea de Windows); de la consola se lee
; una línea entera en UTF-16 y se va dando en UTF-8.
w_read:
    mov rbx, rdx
    mov rcx, rdi
    call manija
    mov [rsp+96], rax
    test rdi, rdi
    jnz r_archivo
    mov rcx, rax
    lea rdx, [rsp+80]
    LLAMAR IAT_GetConsoleMode
    test eax, eax
    jnz r_consola
r_archivo:
    mov rcx, [rsp+96]
    mov rdx, rsi
    mov r8, rbx
    lea r9, [rsp+64]
    mov qword ptr [rsp+32], 0
    LLAMAR IAT_ReadFile
    test eax, eax
    jnz r_leido
    ; ERROR_BROKEN_PIPE: el otro lado cerró la tubería, que es el final de la entrada.
    LLAMAR IAT_GetLastError
    cmp eax, 109
    je w_cero
    jmp w_mal
r_leido:
    mov eax, dword ptr [rsp+64]
    test rdi, rdi
    jnz w_fin
    test eax, eax
    jz w_fin
    xor ecx, ecx
    xor edx, edx
r_quitar:
    movzx r8d, byte ptr [rsi+rcx]
    cmp r8d, 13
    je r_salta
    mov byte ptr [rsi+rdx], r8b
    inc edx
r_salta:
    inc ecx
    cmp ecx, eax
    jb r_quitar
    test edx, edx
    jz r_archivo
    mov eax, edx
    jmp w_fin
r_consola:
    mov r12, CONS_POS
    mov rax, [r12]
    cmp rax, [r12+8]
    jb rc_servir
rc_llenar:
    mov rcx, [rsp+96]
    lea rdx, [rsp+128]
    mov r8d, 4096
    lea r9, [rsp+64]
    mov qword ptr [rsp+32], 0
    LLAMAR IAT_ReadConsoleW
    test eax, eax
    jz w_cero
    mov r9d, dword ptr [rsp+64]
    test r9d, r9d
    jz w_cero
    ; Ctrl+Z al principio de la línea: el final de la entrada.
    cmp word ptr [rsp+128], 26
    je w_cero
    mov ecx, 65001
    xor edx, edx
    lea r8, [rsp+128]
    mov rax, CONS_BUF
    mov [rsp+32], rax
    mov qword ptr [rsp+40], CONS_CAP
    mov qword ptr [rsp+48], 0
    mov qword ptr [rsp+56], 0
    LLAMAR IAT_WideCharToMultiByte
    mov r12, CONS_POS
    mov r8, CONS_BUF
    xor ecx, ecx
    xor edx, edx
rc_quitar:
    cmp ecx, eax
    jae rc_listo
    movzx r9d, byte ptr [r8+rcx]
    inc ecx
    cmp r9d, 13
    je rc_quitar
    mov byte ptr [r8+rdx], r9b
    inc edx
    jmp rc_quitar
rc_listo:
    mov qword ptr [r12], 0
    mov [r12+8], rdx
    test rdx, rdx
    jz rc_llenar
    xor eax, eax
rc_servir:
    mov rcx, [r12+8]
    sub rcx, rax
    cmp rcx, rbx
    jbe rc_copiar
    mov rcx, rbx
rc_copiar:
    mov rdx, rcx
    mov r8, CONS_BUF
    add r8, rax
    add rax, rdx
    mov [r12], rax
    mov rdi, rsi
    mov rsi, r8
    rep movsb
    mov rax, rdx
    jmp w_fin

; open(ruta, modo): 0 leer, 577 escribir (vaciándolo), 1089 añadir al final.
w_open:
    mov rbx, rsi
    ANCHA
    mov edx, 80000000h
    mov r12d, 3
    test ebx, ebx
    jz o_abrir
    mov edx, 40000000h
    mov r12d, 2
    test ebx, 400h
    jz o_abrir
    mov edx, 100004h
    mov r12d, 4
o_abrir:
    lea rcx, [rsp+128]
    mov r8d, 7
    xor r9d, r9d
    mov [rsp+32], r12
    mov qword ptr [rsp+40], 80h
    mov qword ptr [rsp+48], 0
    LLAMAR IAT_CreateFileW
    cmp rax, -1
    je w_mal
    jmp w_fin

w_close:
    mov rcx, rdi
    LLAMAR IAT_CloseHandle
    jmp w_cero

; stat(ruta, st): solo el tipo (st_mode, en el byte 24): archivo o carpeta.
w_stat:
    mov rbx, rsi
    ANCHA
    lea rcx, [rsp+128]
    LLAMAR IAT_GetFileAttributesW
    cmp eax, -1
    je st_no
    mov ecx, 8000h
    test eax, 10h
    jz st_poner
    mov ecx, 4000h
st_poner:
    mov dword ptr [rbx+24], ecx
    jmp w_cero
st_no:
    mov rax, -2
    jmp w_fin

w_lseek:
    mov rcx, rdi
    mov r9, rdx
    mov rdx, rsi
    lea r8, [rsp+72]
    LLAMAR IAT_SetFilePointerEx
    test eax, eax
    jz w_mal
    mov rax, [rsp+72]
    jmp w_fin

; mmap(0, n, …): solo se reservan las direcciones (MEM_RESERVE).
w_mmap:
    xor ecx, ecx
    mov rdx, rsi
    mov r8d, 2000h
    mov r9d, 4
    LLAMAR IAT_VirtualAlloc
    test rax, rax
    jz w_mal
    jmp w_fin

; 10 (dirección, n): confirma esas páginas de la reserva (MEM_COMMIT), al empezar y cada vez que crece la memoria.
w_confirmar:
    test rsi, rsi
    jz w_cero
    mov rcx, rdi
    mov rdx, rsi
    mov r8d, 1000h
    mov r9d, 4
    LLAMAR IAT_VirtualAlloc
    test rax, rax
    jz w_mal
    jmp w_cero

w_exit:
    mov ecx, edi
    LLAMAR IAT_ExitProcess

; clock_gettime(_, ts): segundos y nanosegundos desde 1970 (FILETIME cuenta de 100 en 100 ns desde 1601).
w_reloj:
    mov rbx, rsi
    lea rcx, [rsp+72]
    LLAMAR IAT_GetSystemTimePreciseAsFileTime
    mov rax, [rsp+72]
    mov rcx, 019DB1DED53E8000h
    sub rax, rcx
    xor edx, edx
    mov rcx, 10000000
    div rcx
    imul rdx, rdx, 100
    mov [rbx], rax
    mov [rbx+8], rdx
    jmp w_cero

; 500 (destino, capacidad): la línea de órdenes del proceso, en UTF-8; con capacidad 0, cuántos bytes ocupa. Se
; lee del PEB (gs:[60h]): sus parámetros (+20h) guardan la línea como UNICODE_STRING en +70h (largo en bytes) y +78h.
w_ordenes:
    mov rax, qword ptr gs:[60h]
    mov rax, [rax+20h]
    movzx r9d, word ptr [rax+70h]
    shr r9d, 1
    mov r8, [rax+78h]
    mov ecx, 65001
    xor edx, edx
    mov [rsp+32], rdi
    mov [rsp+40], rsi
    mov qword ptr [rsp+48], 0
    mov qword ptr [rsp+56], 0
    LLAMAR IAT_WideCharToMultiByte
    mov eax, eax
    jmp w_fin

; mkdir(ruta): crea la carpeta; -17 si ya había algo con ese nombre (ERROR_ALREADY_EXISTS), como en Linux.
w_mkdir:
    ANCHA
    lea rcx, [rsp+128]
    xor edx, edx
    LLAMAR IAT_CreateDirectoryW
    test eax, eax
    jnz w_cero
    LLAMAR IAT_GetLastError
    cmp eax, 183
    jne w_mal
    mov rax, -17
    jmp w_fin

; unlink(ruta): borra el archivo. Sin DeleteFileW: se abre para borrarlo al cerrarlo (DELETE y
; FILE_FLAG_DELETE_ON_CLOSE). Una carpeta no se abre así, de modo que no se borra, como en Linux.
w_unlink:
    ANCHA
    lea rcx, [rsp+128]
    mov edx, 10000h
    mov r8d, 7
    xor r9d, r9d
    mov qword ptr [rsp+32], 3
    mov qword ptr [rsp+40], 4000000h
    mov qword ptr [rsp+48], 0
    LLAMAR IAT_CreateFileW
    cmp rax, -1
    je w_mal
    mov rcx, rax
    LLAMAR IAT_CloseHandle
    jmp w_cero

; El manejador de un descriptor: 0, 1 y 2 son la entrada, la salida y la de errores; los demás ya lo son.
manija:
    mov rax, rcx
    cmp rcx, 2
    ja m_fin
    sub rsp, 40
    mov rax, -10
    sub rax, rcx
    mov rcx, rax
    LLAMAR IAT_GetStdHandle
    add rsp, 40
m_fin:
    ret

; ---------- sistema: herramientas/sistema_linux_x64.s, con `call llamada` en vez de `syscall` ----------
sistema::
    push rbp
    mov rbp, rsp
    push rbx
    push r12
    push r13
    push r14
    push r11
    sub rsp, 4352
    mov rcx, [rbp+32]
    cmp rcx, 4000
    ja x_fallo
    mov rsi, [rbp+40]
    add rsi, r15
    lea rdi, [rbp-4392]
    rep movsb
    mov byte ptr [rdi], 0
    mov rax, [rbp+48]
    cmp rax, 0
    je x_leer_archivo
    cmp rax, 1
    je x_escribir
    cmp rax, 2
    je x_agregar
    cmp rax, 3
    je x_existe
    cmp rax, 4
    je x_leer_linea
    cmp rax, 5
    je x_ordenes
    cmp rax, 8
    je x_estado
    cmp rax, 10
    je x_crear_carpeta
    cmp rax, 11
    je x_borrar
    cmp rax, 14
    je x_escribir_error
x_fallo:
    mov rax, -1
x_fin:
    lea rsp, [rbp-40]
    pop r11
    pop r14
    pop r13
    pop r12
    pop rbx
    pop rbp
    ret 40
x_escribir:
    mov esi, 577
    jmp x_abrir_escribir
x_agregar:
    mov esi, 1089
x_abrir_escribir:
    lea rdi, [rbp-4392]
    mov edx, 420
    mov eax, 2
    call llamada
    test rax, rax
    js x_fallo
    mov rbx, rax
    mov r12, [rbp+24]
    add r12, r15
    mov r13, [rbp+16]
x_bucle_w:
    test r13, r13
    jz x_cerrar_bien
    mov rdi, rbx
    mov rsi, r12
    mov rdx, r13
    mov eax, 1
    call llamada
    test rax, rax
    jle x_cerrar_mal
    add r12, rax
    sub r13, rax
    jmp x_bucle_w
x_cerrar_bien:
    mov rdi, rbx
    mov eax, 3
    call llamada
    xor eax, eax
    jmp x_fin
x_cerrar_mal:
    mov rdi, rbx
    mov eax, 3
    call llamada
    jmp x_fallo
x_existe:
    lea rdi, [rbp-4392]
    lea rsi, [rbp-288]
    mov eax, 4
    call llamada
    test rax, rax
    jnz x_no_existe
    mov eax, [rbp-288+24]
    and eax, 0F000h
    cmp eax, 8000h
    jne x_no_existe
    mov eax, 1
    jmp x_fin
x_no_existe:
    xor eax, eax
    jmp x_fin
x_leer_archivo:
    lea rdi, [rbp-4392]
    xor esi, esi
    xor edx, edx
    mov eax, 2
    call llamada
    test rax, rax
    js x_fallo
    mov rbx, rax
    mov rdi, rbx
    xor esi, esi
    mov edx, 2
    mov eax, 8
    call llamada
    test rax, rax
    js x_cerrar_mal
    mov r13, rax
    mov rdi, rbx
    xor esi, esi
    xor edx, edx
    mov eax, 8
    call llamada
    test r13, r13
    jz x_cerrar_vacio
    call x_pedir
    mov r14, rax
    mov r12, rax
    mov rax, r13
    push rax
x_bucle_r:
    test r13, r13
    jz x_leido
    mov rdi, rbx
    lea rsi, [r15+r12]
    mov rdx, r13
    xor eax, eax
    call llamada
    test rax, rax
    jle x_leido_mal
    add r12, rax
    sub r13, rax
    jmp x_bucle_r
x_leido_mal:
    pop rax
    jmp x_cerrar_mal
x_leido:
    mov rdi, rbx
    mov eax, 3
    call llamada
    pop rax
    shl r14, 32
    or rax, r14
    jmp x_fin
x_cerrar_vacio:
    mov rdi, rbx
    mov eax, 3
    call llamada
    xor eax, eax
    jmp x_fin
x_leer_linea:
    xor r13d, r13d
x_bucle_l:
    cmp r13, 4095
    jae x_linea
    xor edi, edi
    lea rsi, [rbp-4392]
    add rsi, r13
    mov edx, 1
    xor eax, eax
    call llamada
    cmp rax, 1
    jne x_fin_entrada
    lea rsi, [rbp-4392]
    movzx eax, byte ptr [rsi+r13]
    inc r13
    cmp al, 10
    je x_linea
    jmp x_bucle_l
x_fin_entrada:
    test r13, r13
    jz x_fallo
x_linea:
    call x_pedir
    mov r14, rax
    lea rdi, [r15+rax]
    lea rsi, [rbp-4392]
    mov rcx, r13
    rep movsb
    mov rax, r13
    shl r14, 32
    or rax, r14
    jmp x_fin
; op 5: los argumentos, como un byte 1 y la línea de órdenes de Windows entera (los separa el runtime). En Linux no
; hay `op` 5: el runtime lee /proc/self/cmdline.
x_ordenes:
    xor edi, edi
    xor esi, esi
    mov eax, 500
    call llamada
    test rax, rax
    jle x_fallo
    mov rbx, rax
    lea r13, [rax+1]
    call x_pedir
    mov r14, rax
    mov byte ptr [r15+rax], 1
    lea rdi, [r15+rax+1]
    mov rsi, rbx
    mov eax, 500
    call llamada
    mov rax, r13
    shl r14, 32
    or rax, r14
    jmp x_fin
; op 14: escribe los datos en la salida de errores.
x_escribir_error:
    mov rsi, [rbp+24]
    add rsi, r15
    mov rdx, [rbp+16]
    mov edi, 2
    mov eax, 1
    call llamada
    xor eax, eax
    jmp x_fin
; op 8: el tamaño del archivo ([rbp+16] = 0); -2 si no es un archivo, -3 si no existe. La fecha de la última
; modificación ([rbp+16] = 1) aquí no se sabe dar: -1.
x_estado:
    lea rdi, [rbp-4392]
    lea rsi, [rbp-288]
    mov eax, 4
    call llamada
    test rax, rax
    jnz x_sin_estado
    cmp dword ptr [rbp+16], 1
    je x_fallo
    mov eax, [rbp-288+24]
    and eax, 0F000h
    cmp eax, 8000h
    jne x_no_es_archivo
    lea rdi, [rbp-4392]
    xor esi, esi
    xor edx, edx
    mov eax, 2
    call llamada
    test rax, rax
    js x_fallo
    mov rbx, rax
    mov rdi, rbx
    xor esi, esi
    mov edx, 2
    mov eax, 8
    call llamada
    mov r13, rax
    mov rdi, rbx
    mov eax, 3
    call llamada
    mov rax, r13
    jmp x_fin
x_sin_estado:
    mov rax, -3
    jmp x_fin
x_no_es_archivo:
    mov rax, -2
    jmp x_fin
; op 10: crea la carpeta; que ya exista (-17) no es un fallo.
x_crear_carpeta:
    lea rdi, [rbp-4392]
    mov esi, 493
    mov eax, 83
    call llamada
    cmp rax, -17
    je x_hecho
    test rax, rax
    jnz x_fallo
x_hecho:
    xor eax, eax
    jmp x_fin
; op 11: borra el archivo.
x_borrar:
    lea rdi, [rbp-4392]
    mov eax, 87
    call llamada
    test rax, rax
    jnz x_fallo
    jmp x_fin
; Pide r13 bytes al runtime: `nativo.rau` pone detrás la llamada a `rau_wasm_reservar` y el `ret`.
x_pedir:
    push r13
todo ENDP
END
