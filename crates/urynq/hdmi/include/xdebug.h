/* Debug messages are off, as in the BSP's default build. */
#pragma once
#define XDBG_DEBUG_GENERAL 0
#define XDBG_DEBUG_ERROR 0
#define xdbg_printf(type, ...) ((void)0)
