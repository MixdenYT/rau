.intel_syntax noprefix
# __rau_sistema(op, ruta, n_ruta, datos, n_datos): [rbp+48]=op [rbp+40]=ruta [rbp+32]=n_ruta [rbp+24]=datos [rbp+16]=n_datos
sistema:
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
  ja fallo
  mov rsi, [rbp+40]
  add rsi, r15
  lea rdi, [rbp-4392]
  rep movsb
  mov byte ptr [rdi], 0
  mov rax, [rbp+48]
  cmp rax, 0
  je leer_archivo
  cmp rax, 1
  je escribir
  cmp rax, 2
  je agregar
  cmp rax, 3
  je existe
  cmp rax, 4
  je leer_linea
fallo:
  mov rax, -1
fin:
  lea rsp, [rbp-40]
  pop r11
  pop r14
  pop r13
  pop r12
  pop rbx
  pop rbp
  ret 40
escribir:
  mov esi, 577
  jmp abrir_escribir
agregar:
  mov esi, 1089
abrir_escribir:
  lea rdi, [rbp-4392]
  mov edx, 420
  mov eax, 2
  syscall
  test rax, rax
  js fallo
  mov rbx, rax
  mov r12, [rbp+24]
  add r12, r15
  mov r13, [rbp+16]
# Un ejecutable (empieza por 0x7F "ELF") se deja con permiso de ejecución: fchmod(fd, 0755).
  cmp r13, 4
  jb bucle_w
  cmp dword ptr [r12], 0x464c457f
  jne bucle_w
  mov rdi, rbx
  mov esi, 493
  mov eax, 91
  syscall
bucle_w:
  test r13, r13
  jz cerrar_bien
  mov rdi, rbx
  mov rsi, r12
  mov rdx, r13
  mov eax, 1
  syscall
  test rax, rax
  jle cerrar_mal
  add r12, rax
  sub r13, rax
  jmp bucle_w
cerrar_bien:
  mov rdi, rbx
  mov eax, 3
  syscall
  xor eax, eax
  jmp fin
cerrar_mal:
  mov rdi, rbx
  mov eax, 3
  syscall
  jmp fallo
existe:
  lea rdi, [rbp-4392]
  lea rsi, [rbp-288]
  mov eax, 4
  syscall
  test rax, rax
  jnz no_existe
  mov eax, [rbp-288+24]
  and eax, 0xF000
  cmp eax, 0x8000
  jne no_existe
  mov eax, 1
  jmp fin
no_existe:
  xor eax, eax
  jmp fin
leer_archivo:
  lea rdi, [rbp-4392]
  xor esi, esi
  xor edx, edx
  mov eax, 2
  syscall
  test rax, rax
  js fallo
  mov rbx, rax
  mov rdi, rbx
  xor esi, esi
  mov edx, 2
  mov eax, 8
  syscall
  test rax, rax
  jg con_tamano
# Sin tamaño (los archivos de /proc dicen 0, y una tubería no deja moverse): se cuenta leyéndolo entero y se
# vuelve a abrir.
  xor r13d, r13d
contar:
  mov rdi, rbx
  lea rsi, [rbp-288]
  mov edx, 240
  xor eax, eax
  syscall
  test rax, rax
  jle contado
  add r13, rax
  jmp contar
contado:
  mov rdi, rbx
  mov eax, 3
  syscall
  lea rdi, [rbp-4392]
  xor esi, esi
  xor edx, edx
  mov eax, 2
  syscall
  test rax, rax
  js fallo
  mov rbx, rax
  jmp medido
con_tamano:
  mov r13, rax
  mov rdi, rbx
  xor esi, esi
  xor edx, edx
  mov eax, 8
  syscall
medido:
  test r13, r13
  jz cerrar_vacio
  call pedir
  mov r14, rax
  mov r12, rax
  mov rax, r13
  push rax
bucle_r:
  test r13, r13
  jz leido
  mov rdi, rbx
  lea rsi, [r15+r12]
  mov rdx, r13
  xor eax, eax
  syscall
  test rax, rax
  jle leido_mal
  add r12, rax
  sub r13, rax
  jmp bucle_r
leido_mal:
  pop rax
  jmp cerrar_mal
leido:
  mov rdi, rbx
  mov eax, 3
  syscall
  pop rax
  shl r14, 32
  or rax, r14
  jmp fin
cerrar_vacio:
  mov rdi, rbx
  mov eax, 3
  syscall
  xor eax, eax
  jmp fin
leer_linea:
  xor r13d, r13d
bucle_l:
  cmp r13, 4095
  jae linea
  xor edi, edi
  lea rsi, [rbp-4392]
  add rsi, r13
  mov edx, 1
  xor eax, eax
  syscall
  cmp rax, 1
  jne fin_entrada
  lea rsi, [rbp-4392]
  movzx eax, byte ptr [rsi+r13]
  inc r13
  cmp al, 10
  je linea
  jmp bucle_l
fin_entrada:
  test r13, r13
  jz fallo
linea:
  call pedir
  mov r14, rax
  lea rdi, [r15+rax]
  lea rsi, [rbp-4392]
  mov rcx, r13
  rep movsb
  mov rax, r13
  shl r14, 32
  or rax, r14
  jmp fin
# Pide r13 bytes al runtime (rau_wasm_reservar, con la convención de este generador: el argumento en la pila).
pedir:
  push r13
  .byte 0xe8
  .long 0
  ret
