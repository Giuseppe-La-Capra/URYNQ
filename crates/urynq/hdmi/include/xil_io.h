/* Registers are plain memory-mapped words. */
#pragma once
#include "xil_printf.h"
#include "xil_types.h"
#include "xstatus.h"
#define INLINE __inline__
static inline u8 Xil_In8(UINTPTR address) { return *(volatile u8 *)address; }
static inline u16 Xil_In16(UINTPTR address) { return *(volatile u16 *)address; }
static inline u32 Xil_In32(UINTPTR address) { return *(volatile u32 *)address; }
static inline u64 Xil_In64(UINTPTR address) { return *(volatile u64 *)address; }
static inline void Xil_Out8(UINTPTR address, u8 value) { *(volatile u8 *)address = value; }
static inline void Xil_Out16(UINTPTR address, u16 value) { *(volatile u16 *)address = value; }
static inline void Xil_Out32(UINTPTR address, u32 value) { *(volatile u32 *)address = value; }
static inline void Xil_Out64(UINTPTR address, u64 value) { *(volatile u64 *)address = value; }
