.intel_syntax noprefix
.text
.global _start
.type _start,@function
_start:
 xor ebp,ebp
 mov rsi,[rsp]
 lea rdx,[rsp+8]
 lea rdi,[rip+main]
 xor ecx,ecx
 xor r8d,r8d
 xor r9d,r9d
 and rsp,-16
 call __libc_start_main
 ud2
.section .note.GNU-stack,"",@progbits
