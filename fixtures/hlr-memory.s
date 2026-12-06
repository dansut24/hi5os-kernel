.intel_syntax noprefix
.section .text.entry,"ax"
.global hi5_entry
hi5_entry:
 mov eax,9
 xor edi,edi
 mov esi,12288
 mov edx,3
 mov r10d,0x22
 mov r8,-1
 xor r9d,r9d
 syscall
 test rax,rax
 js fail
 mov r12,rax
 cmp qword ptr [r12],0
 jne fail
 mov qword ptr [r12],17
 mov eax,10
 mov rdi,r12
 mov esi,12288
 mov edx,1
 syscall
 test rax,rax
 jne fail
 cmp qword ptr [r12],17
 jne fail
 mov eax,10
 mov rdi,r12
 mov esi,12288
 mov edx,3
 syscall
 test rax,rax
 jne fail
 mov qword ptr [r12],19
 mov eax,11
 mov rdi,r12
 mov esi,12288
 syscall
 test rax,rax
 jne fail
 mov eax,9
 xor edi,edi
 mov esi,16384
 mov edx,3
 mov r10d,0x22
 mov r8,-1
 xor r9d,r9d
 syscall
 test rax,rax
 js fail
 mov r12,rax
 mov qword ptr [r12],0x1122
 mov qword ptr [r12+4096],0x3344
 mov eax,158
 mov edi,0x1002
 mov rsi,r12
 syscall
 test rax,rax
 jne fail
 cmp qword ptr fs:[0],0x1122
 jne fail
 mov eax,158
 mov edi,0x1003
 lea rsi,[r12+8]
 syscall
 test rax,rax
 jne fail
 cmp [r12+8],r12
 jne fail
 mov eax,56
 mov edi,0xd0f00
 lea rsi,[r12+16384-16]
 xor edx,edx
 xor r10d,r10d
 lea r8,[r12+4096]
 syscall
 test rax,rax
 js fail
 jz child
 mov r13,rax
 mov r14d,1000
wait_child:
 cmp qword ptr [r12+16],0x7788
 je done
 cmp qword ptr [r12+16],0xdead
 je fail
 mov eax,24
 syscall
 dec r14d
 jnz wait_child
 jmp fail
done:
 cmp qword ptr fs:[0],0x1122
 jne fail
 cmp [r12+24],r13
 jne fail
 mov edi,42
 jmp finish
child:
 cmp qword ptr fs:[0],0x3344
 jne child_fail
 mov eax,186
 syscall
 mov [r12+24],rax
 mov qword ptr [r12+16],0x7788
 xor edi,edi
 mov eax,60
 syscall
 ud2
child_fail:
 mov qword ptr [r12+16],0xdead
 mov edi,43
 mov eax,60
 syscall
 ud2
fail:
 mov edi,43
finish:
 mov eax,231
 syscall
 ud2
.section .data,"aw"
.quad 0
.section .note.GNU-stack,"",@progbits
