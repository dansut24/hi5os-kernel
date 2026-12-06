.intel_syntax noprefix
.section .text.entry,"ax"
.global hi5_entry
hi5_entry:
 mov eax,257
 mov rdi,-100
 lea rsi,[rip+path]
 xor edx,edx
 xor r10d,r10d
 syscall
 test rax,rax
 js fail
 mov r13,rax
 mov eax,0
 mov rdi,r13
 lea rsi,[rsp-32]
 mov edx,4
 syscall
 cmp rax,4
 jne fail
 cmp dword ptr [rsp-32],0x464c457f
 jne fail
 mov eax,17
 mov rdi,r13
 lea rsi,[rsp-32]
 mov edx,4
 xor r10d,r10d
 syscall
 cmp rax,4
 jne fail
 cmp dword ptr [rsp-32],0x464c457f
 jne fail
 mov eax,8
 mov rdi,r13
 xor esi,esi
 mov edx,1
 syscall
 cmp rax,4
 jne fail
 mov eax,5
 mov rdi,r13
 lea rsi,[rsp-192]
 syscall
 test rax,rax
 jne fail
 cmp qword ptr [rsp-144],64
 jle fail
 mov eax,5
 mov rdi,r13
 lea rsi,[rip+path]
 syscall
 cmp rax,-14
 jne fail
 mov eax,3
 mov rdi,r13
 syscall
 test rax,rax
 jne fail
 mov eax,0
 mov rdi,r13
 lea rsi,[rsp-32]
 mov edx,4
 syscall
 cmp rax,-9
 jne fail
 mov eax,228
 mov edi,1
 lea rsi,[rsp-32]
 syscall
 test rax,rax
 jne fail
 cmp qword ptr [rsp-24],1000000000
 jae fail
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
 mov eax,202
 mov rdi,r12
 mov esi,128
 mov edx,1
 xor r10d,r10d
 syscall
 cmp rax,-11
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
 mov r14d,1000
parent_wait:
 cmp dword ptr [r12+4],1
 je wake
 mov eax,24
 syscall
 dec r14d
 jnz parent_wait
 jmp fail
wake:
 mov dword ptr [r12],1
 mov eax,202
 mov rdi,r12
 mov esi,129
 mov edx,1
 syscall
 // Linux may schedule parent between child ready flag and WAIT.
 // Accept EAGAIN at child if value changed before entry; never claim
 // guest wake success from host output alone.
 cmp rax,1
 ja fail
 mov r15,rax
 mov r14d,1000
wait_done:
 cmp dword ptr [r12+8],1
 je done
 cmp dword ptr [r12+8],2
 je fail
 mov eax,24
 syscall
 dec r14d
 jnz wait_done
 jmp fail
done:
 mov edi,42
 jmp finish
child:
 mov dword ptr [r12+4],1
 mov eax,202
 mov rdi,r12
 mov esi,128
 xor edx,edx
 xor r10d,r10d
 syscall
 test rax,rax
 je child_ok
 cmp rax,-11
 jne child_fail
child_ok:
 cmp dword ptr [r12],1
 jne child_fail
 mov dword ptr [r12+8],1
 xor edi,edi
 mov eax,60
 syscall
 ud2
child_fail:
 mov dword ptr [r12+8],2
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
.section .rodata,"a"
path: .asciz "target/hi5-fixture/hlr-services.elf"
.section .data,"aw"
.quad 0
.section .note.GNU-stack,"",@progbits
