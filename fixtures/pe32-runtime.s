.intel_syntax noprefix
.text
.globl _hi5_entry
_hi5_entry:
    push ebx
    mov ebx, esp
    call dword ptr [__imp__GetCurrentProcessId@0]
    cmp eax, 1
    jne failed
    push 1234
    call dword ptr [__imp__SetLastError@4]
    cmp esp, ebx
    jne failed
    call dword ptr [__imp__GetLastError@0]
    cmp eax, 1234
    jne failed
    mov eax, dword ptr fs:[0x18]
    cmp dword ptr [eax+0x34], 1234
    jne failed
    mov eax, dword ptr fs:[0x30]
    mov eax, dword ptr [eax+8]
    cmp word ptr [eax], 0x5a4d
    jne failed
    push 42
    call dword ptr [__imp__ExitProcess@4]
    ud2
failed:
    push 1
    call dword ptr [__imp__ExitProcess@4]
    ud2
