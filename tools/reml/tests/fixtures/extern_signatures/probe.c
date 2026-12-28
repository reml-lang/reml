// どの型で呼んでも、整数と浮動小数点のレジスタの両方に答える関数。
// 呼び出し側が別の種類のレジスタを使うと、値が合わなくなる。
__asm__(".globl _probe\n"
        ".p2align 2\n"
        "_probe:\n"
        "  add x0, x0, #1\n"
        "  fmov d1, #0.5\n"
        "  fadd d0, d0, d1\n"
        "  ret\n"
        ".globl _probe_single\n"
        ".p2align 2\n"
        "_probe_single:\n"
        "  add x0, x0, #1\n"
        "  fmov s1, #0.5\n"
        "  fadd s0, s0, s1\n"
        "  ret\n");
