.intel_syntax noprefix
.text
.globl _hi5_entry
_hi5_entry:
    push ebx
    push esi
    mov esi,esp
    call dword ptr [__imp__GetCurrentThreadId@0]
    cmp eax,1
    jne failed
    push 25
    call dword ptr [__imp_Hi5Add@4]
    cmp eax,42
    jne failed
    call dword ptr [__imp_Hi5Ordinal@0]
    cmp eax,17
    jne failed
    lea eax,[dllname]
    push eax
    call dword ptr [__imp__GetModuleHandleA@4]
    test eax,eax
    jz failed
    mov ebx,eax
    lea eax,[exportname]
    push eax
    push ebx
    call dword ptr [__imp__GetProcAddress@8]
    test eax,eax
    jz failed
    push 6
    call eax
    cmp eax,23
    jne failed
    push 7
    push ebx
    call dword ptr [__imp__GetProcAddress@8]
    test eax,eax
    jz failed
    call eax
    cmp eax,17
    jne failed
    push 99
    push ebx
    call dword ptr [__imp__GetProcAddress@8]
    test eax,eax
    jnz failed
    call dword ptr [__imp__TlsAlloc@0]
    cmp eax,0
    jne failed
    mov ebx,eax
    push 0x12345678
    push ebx
    call dword ptr [__imp__TlsSetValue@8]
    cmp eax,1
    jne failed
    push ebx
    call dword ptr [__imp__TlsGetValue@4]
    cmp eax,0x12345678
    jne failed
    mov eax,dword ptr fs:[0xe10]
    cmp eax,0x12345678
    jne failed
    push ebx
    call dword ptr [__imp__TlsFree@4]
    cmp eax,1
    jne failed
    push ebx
    call dword ptr [__imp__TlsGetValue@4]
    test eax,eax
    jnz failed
    call dword ptr [__imp__GetLastError@0]
    cmp eax,87
    jne failed
    cmp esp,esi
    jne failed
    push 73
    call dword ptr [__imp__ExitProcess@4]
    ud2
failed:
    push 1
    call dword ptr [__imp__ExitProcess@4]
    ud2
.section .rdata,"dr"
dllname: .asciz "h5x86.dll"
exportname: .asciz "Hi5Add@4"
