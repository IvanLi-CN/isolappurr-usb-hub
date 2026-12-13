/*
 * Keep the `global_asm!` boot literal pool inside `.rwtext`, ahead of the code
 * that loads it.
 *
 * esp-hal 1.0.0 places `__pre_init` in `.rwtext`, but its literal pool is a
 * bare `.literal` section that the stock scripts collect into `.text`. When
 * the linker orders that pool after `__pre_init`, newer esp-16 toolchains
 * reject the `l32r` as a forward reference and the probe image fails to link.
 * Claiming the pool here keeps the loads in range on every toolchain.
 */
SECTIONS {
  .rwtext : ALIGN(4)
  {
    KEEP(*(.literal))
  } > RWTEXT
}
