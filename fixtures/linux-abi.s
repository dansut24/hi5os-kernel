.intel_syntax noprefix
.section .text.entry,"ax"
.global hi5_entry
hi5_entry:
    cmp qword ptr [rsp],1
    jne fail
    cmp qword ptr [rsp+8],0
    je fail
    test rsp,15
    jne fail
    mov eax,39
    syscall
    test rax,rax
    jle fail
    mov eax,1
    mov edi,99
    lea rsi,[rip+message]
    mov edx,13
    syscall
    cmp rax,-9
    jne fail
    mov eax,1
    mov edi,1
    mov esi,1
    mov edx,13
    syscall
    cmp rax,-14
    jne fail
    mov eax,0x7fffffff
    syscall
    cmp rax,-38
    jne fail
    mov eax,1
    mov edi,1
    lea rsi,[rip+message]
    mov edx,13
    syscall
    cmp rax,13
    jne fail
    mov edi,42
    jmp finish
fail:
    mov edi,43
finish:
    mov eax,60
    syscall
    ud2
.section .rodata,"a"
message:
    .ascii "Hi5Linux ABI\n"
.section .data,"aw"
    .quad 0
.section .note.GNU-stack,"",@progbits
