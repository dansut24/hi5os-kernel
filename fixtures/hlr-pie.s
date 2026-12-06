.intel_syntax noprefix
.text
.global _start
_start:
 lea rax,[rip+local_answer]
 cmp rax,[rip+local_ptr]
 jne fail
 call qword ptr [rip+local_ptr]
 cmp eax,17
 jne fail
 call hlr_answer@PLT
 mov edi,eax
 jmp finish
fail:
 mov edi,43
finish:
 mov eax,60
 syscall
 ud2
local_answer:
 mov eax,17
 ret
.section .data.rel.ro,"aw"
.p2align 3
local_ptr: .quad local_answer
.section .note.GNU-stack,"",@progbits
