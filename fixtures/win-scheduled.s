# Independent Windows x64 ABI fixture: imported Win32 calls, actual two-thread work.
.text
.globl hi5_entry
hi5_entry:
    subq $40, %rsp
    callq *__imp_GetCurrentThreadId(%rip)
    testl %eax,%eax
    jz failed
    movl %eax,%r12d
    movl $3,%r13d
loop:
    lock incq shared_count(%rip)
    # Busy wait across PIT preemption; do not rely on Sleep for all switches.
    movl $30000000,%ecx
spin:
    pause
    decl %ecx
    jne spin
    movl $10,%ecx
    callq *__imp_Sleep(%rip)
    callq *__imp_GetCurrentThreadId(%rip)
    cmpl %r12d,%eax
    jne failed
    decl %r13d
    jne loop
    movl $73,%ecx
    callq *__imp_ExitThread(%rip)
    ud2
failed:
    movl $99,%ecx
    callq *__imp_ExitThread(%rip)
    ud2
.data
.p2align 3
shared_count:
    .quad 0
