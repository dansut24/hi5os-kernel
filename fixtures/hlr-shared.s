.intel_syntax noprefix
.text
.global hlr_answer
.type hlr_answer,@function
hlr_answer:
 mov eax,42
 ret
.section .note.GNU-stack,"",@progbits
