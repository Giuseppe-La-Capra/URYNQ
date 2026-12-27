/* Enough of libmetal for the RFdc driver: registers are plain memory-mapped words. */
#pragma once
#include <stdlib.h>
#include <string.h>
#include <math.h>
#include "xil_types.h"
typedef unsigned long metal_phys_addr_t;
struct metal_device;
struct metal_io_region { void *virt; };
#define METAL_IO(type, bits) \
	static inline type metal_io_read##bits(struct metal_io_region *io, unsigned long off) \
	{ return *(volatile type *)((char *)io->virt + off); } \
	static inline void metal_io_write##bits(struct metal_io_region *io, unsigned long off, type v) \
	{ *(volatile type *)((char *)io->virt + off) = v; }
METAL_IO(u8, 8)
METAL_IO(u16, 16)
METAL_IO(u32, 32)
METAL_IO(u64, 64)
#undef METAL_IO
static inline void *metal_allocate_memory(size_t size) { return malloc(size); }
static inline void metal_io_init(struct metal_io_region *io, void *virt, const metal_phys_addr_t *physmap,
				 size_t size, unsigned page_shift, unsigned int flags, const void *ops)
{ (void)physmap; (void)size; (void)page_shift; (void)flags; (void)ops; io->virt = virt; }
enum metal_log_level {
	METAL_LOG_EMERGENCY, METAL_LOG_ALERT, METAL_LOG_CRITICAL, METAL_LOG_ERROR,
	METAL_LOG_WARNING, METAL_LOG_NOTICE, METAL_LOG_INFO, METAL_LOG_DEBUG,
};
void urynq_rfdc_log(enum metal_log_level level, const char *format, ...);
#define metal_log(level, ...) urynq_rfdc_log(level, __VA_ARGS__)
