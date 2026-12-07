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
  cmp rax, 7
  je esperar
  cmp rax, 8
  je estado
  cmp rax, 9
  je ejecutar
  cmp rax, 10
  je crear_carpeta
  cmp rax, 11
  je borrar
  cmp rax, 12
  je leer_trozo
  cmp rax, 13
  je llamada_cruda
  cmp rax, 14
  je escribir_error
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
# op 14: escribe los datos en la salida de errores: write(2, datos, n).
escribir_error:
  mov rsi, [rbp+24]
  add rsi, r15
  mov rdx, [rbp+16]
  mov edi, 2
  mov eax, 1
  syscall
  xor eax, eax
  jmp fin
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
# op 12: hasta [rbp+16] bytes de la entrada (4095 como mucho de una vez), con un solo read: los que haya.
leer_trozo:
  mov rdx, [rbp+16]
  cmp rdx, 4095
  jbe trozo_medido
  mov edx, 4095
trozo_medido:
  xor edi, edi
  lea rsi, [rbp-4392]
  xor eax, eax
  syscall
  cmp rax, -4
  je leer_trozo
  test rax, rax
  jle fallo
  mov r13, rax
  jmp linea
# op 13: una llamada al sistema cualquiera. [rbp+24] apunta a 7 números de 64 bits: el de la llamada y sus 6
# argumentos; cada bit de [rbp+16] dice si ese argumento es una dirección de la memoria del programa. Devuelve lo
# que devuelva el sistema (negativo: el error).
llamada_cruda:
  push r8
  push r9
  push r10
  mov rbx, [rbp+24]
  add rbx, r15
  mov r12, [rbp+16]
  mov rdi, [rbx+8]
  test r12b, 1
  jz cruda_2
  add rdi, r15
cruda_2:
  mov rsi, [rbx+16]
  test r12b, 2
  jz cruda_3
  add rsi, r15
cruda_3:
  mov rdx, [rbx+24]
  test r12b, 4
  jz cruda_4
  add rdx, r15
cruda_4:
  mov r10, [rbx+32]
  test r12b, 8
  jz cruda_5
  add r10, r15
cruda_5:
  mov r8, [rbx+40]
  test r12b, 16
  jz cruda_6
  add r8, r15
cruda_6:
  mov r9, [rbx+48]
  test r12b, 32
  jz cruda_ya
  add r9, r15
cruda_ya:
  mov rax, [rbx]
  syscall
  pop r10
  pop r9
  pop r8
  jmp fin
# op 7: espera [rbp+24] segundos y [rbp+16] nanosegundos: nanosleep({segundos, nanosegundos}, lo que falta), otra vez si lo corta una señal.
esperar:
  mov eax, [rbp+24]
  mov [rbp-288], rax
  mov eax, [rbp+16]
  mov [rbp-280], rax
sigue_esperando:
  lea rdi, [rbp-288]
  mov rsi, rdi
  mov eax, 35
  syscall
  cmp rax, -4
  je sigue_esperando
  xor eax, eax
  jmp fin
# op 8: stat(ruta): el tamaño ([rbp+16] = 0; -2 si no es un archivo) o los segundos de la última modificación (1);
# -3 si no existe.
estado:
  lea rdi, [rbp-4392]
  lea rsi, [rbp-288]
  mov eax, 4
  syscall
  test rax, rax
  jnz sin_estado
  mov rax, [rbp-288+88]
  cmp dword ptr [rbp+16], 1
  je fin
  mov eax, [rbp-288+24]
  and eax, 0xF000
  cmp eax, 0x8000
  jne no_es_archivo
  mov rax, [rbp-288+48]
  jmp fin
sin_estado:
  mov rax, -3
  jmp fin
no_es_archivo:
  mov rax, -2
  jmp fin
# op 9: fork(); el hijo monta argv y envp en la pila con lo que hay en `datos` (cuántos de cada, y los textos
# terminados en 0) y hace execve(ruta, argv, envp), o sale con 127; el padre espera (wait4) y devuelve el código
# de salida, o 128 + la señal.
ejecutar:
  mov eax, 57
  syscall
  test rax, rax
  js fallo
  jnz padre
  mov r12, [rbp+24]
  add r12, r15
  mov r13d, [r12]
  mov r14d, [r12+4]
  lea rsi, [r12+8]
  lea rax, [r13+r14+2]
  shl rax, 3
  sub rsp, rax
  and rsp, -16
  mov rdi, rsp
  mov rbx, rsp
h_args:
  test r13, r13
  jz h_fin_args
  mov [rdi], rsi
  add rdi, 8
h_salta:
  lodsb
  test al, al
  jnz h_salta
  dec r13
  jmp h_args
h_fin_args:
  mov qword ptr [rdi], 0
  add rdi, 8
  mov rdx, rdi
h_env:
  test r14, r14
  jz h_fin_env
  mov [rdi], rsi
  add rdi, 8
h_salta2:
  lodsb
  test al, al
  jnz h_salta2
  dec r14
  jmp h_env
h_fin_env:
  mov qword ptr [rdi], 0
  lea rdi, [rbp-4392]
  mov rsi, rbx
  mov eax, 59
  syscall
  mov edi, 127
  mov eax, 60
  syscall
padre:
  mov rbx, rax
p_espera:
  mov rdi, rbx
  lea rsi, [rbp-288]
  xor edx, edx
  push r10
  xor r10d, r10d
  mov eax, 61
  syscall
  pop r10
  cmp rax, -4
  je p_espera
  test rax, rax
  js fallo
  mov eax, [rbp-288]
  mov ecx, eax
  and ecx, 0x7f
  jnz p_senal
  shr eax, 8
  and eax, 0xff
  jmp fin
p_senal:
  lea eax, [rcx+128]
  jmp fin
# op 10: mkdir(ruta, 0755); que ya exista (-17) no es un fallo.
crear_carpeta:
  lea rdi, [rbp-4392]
  mov esi, 493
  mov eax, 83
  syscall
  cmp rax, -17
  je hecho
  test rax, rax
  jnz fallo
hecho:
  xor eax, eax
  jmp fin
# op 11: unlink(ruta)
borrar:
  lea rdi, [rbp-4392]
  mov eax, 87
  syscall
  test rax, rax
  jnz fallo
  jmp fin
# Pide r13 bytes al runtime (rau_wasm_reservar, con la convención de este generador: el argumento en la pila).
pedir:
  push r13
  .byte 0xe8
  .long 0
  ret
