.intel_syntax noprefix
.text
.globl _Hi5Add@4
_Hi5Add@4:
    mov eax,[esp+4]
    add eax,dword ptr [counter]
    ret 4
.globl _Hi5Ordinal@0
_Hi5Ordinal@0:
    mov eax,dword ptr [counter]
    ret
.data
counter: .long 17
