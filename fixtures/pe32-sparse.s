.intel_syntax noprefix
.text
.globl _hi5_entry
_hi5_entry:
    mov eax, dword ptr fs:[0x34]
    cmp eax, 1
    je write_code
    cmp eax, 2
    je execute_data
    cmp eax, 3
    je outside_image
    cmp eax, 4
    je exhaust_pool
    mov eax, dword ptr fs:[0x30]
    mov eax, dword ptr [eax+8]
    cmp word ptr [eax], 0x5a4d
    jne failed
    cmp dword ptr [small_data], 0x13572468
    jne failed
    cmp dword ptr [large_bss], 0
    jne failed
    cmp dword ptr [large_bss+0x6001000], 0
    jne failed
    cmp dword ptr [large_bss+0xbfff000], 0
    jne failed
    mov dword ptr [large_bss], 0x11223344
    mov dword ptr [large_bss+0x6001000], 0x55667788
    mov dword ptr [large_bss+0xbfff000], 0x99aabbcc
    cmp dword ptr [large_bss], 0x11223344
    jne failed
    cmp dword ptr [large_bss+0x6001000], 0x55667788
    jne failed
    cmp dword ptr [large_bss+0xbfff000], 0x99aabbcc
    jne failed
    call dword ptr [__imp__GetCurrentProcessId@0]
    cmp eax, 1
    jne failed
    push 73
    call dword ptr [__imp__ExitProcess@4]
    ud2
write_code:
    mov byte ptr [_hi5_entry], 0
    jmp failed
execute_data:
    lea eax,[large_bss]
    jmp eax
outside_image:
    mov eax,dword ptr fs:[0x30]
    mov eax,dword ptr [eax+8]
    mov eax,dword ptr [eax+0xff00000]
    jmp failed
exhaust_pool:
    lea eax,[large_bss]
    mov ecx, 80
pool_loop:
    mov dword ptr [eax],0x1234
    add eax,4096
    loop pool_loop
    jmp failed
failed:
    push 1
    call dword ptr [__imp__ExitProcess@4]
    ud2
.data
small_data: .long 0x13572468
.bss
.p2align 12
large_bss: .zero 0xc000000
