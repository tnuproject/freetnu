OUTPUT_FORMAT(elf64-x86-64)
ENTRY(kmain)

PHDRS
{
    limine_requests PT_LOAD;
    text PT_LOAD;
    rodata PT_LOAD;
    data PT_LOAD;
    dynamic PT_DYNAMIC;
}

SECTIONS
{
    . = 0xffffffff80000000;
    __kernel_start = .;

    .limine_requests : {
        KEEP(*(.limine_requests_start))
        KEEP(*(.limine_requests))
        KEEP(*(.limine_requests_end))
    } :limine_requests

    . = ALIGN(0x1000);
    /* the loop that unpacks the initramfs starts a page: with an instruction
       across two pages an emulator (QEMU without KVM) runs it ten times slower */
    .text : { *(.text .text._start*) . = ALIGN(4096); *(.text.*decompress_fast*) *(.text.*) } :text

    . = ALIGN(0x1000);
    .rodata : {
        *(.rodata .rodata.*)
        /* the exported symbols (build.rs writes the table, src/ksyms.rs reads it) */
        . = ALIGN(4);
        __ksymtab_start = .;
        KEEP(*(.ksymtab))
        __ksymtab_end = .;
        KEEP(*(.ksymstr))
    } :rodata
    /* KASLR: the kernel is a PIE; Limine applies these relocations at a random base */
    .rela.dyn : { *(.rela.dyn .rela.*) } :rodata
    .dynsym : { *(.dynsym) } :rodata
    .dynstr : { *(.dynstr) } :rodata
    .hash : { *(.hash) } :rodata
    .gnu.hash : { *(.gnu.hash) } :rodata
    /* the linker's hash of this kernel: driver images name the kernel they
       were linked for by it (src/kmod.rs) */
    .note.gnu.build-id : {
        __build_id_start = .;
        KEEP(*(.note.gnu.build-id))
        __build_id_end = .;
    } :rodata

    . = ALIGN(0x1000);
    .data : { *(.data .data.*) } :data
    /* C code built for OpenBSD's ABI (compat/bsd) names the stack guard so */
    __guard_local = __stack_chk_guard;
    .dynamic : { *(.dynamic) } :data :dynamic
    .got : { *(.got .got.*) } :data
    .bss : { *(.bss .bss.*) *(COMMON) } :data

    __kernel_end = .;

    /DISCARD/ : { *(.eh_frame*) *(.note .note.GNU-stack .note.gnu.property) *(.comment) }
}
