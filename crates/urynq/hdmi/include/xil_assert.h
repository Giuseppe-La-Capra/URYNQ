/* A failed assertion is reported and returns from the function; PYNQ's build exits the process. */
#pragma once
#include "xil_types.h"
#include "xparameters.h"
#include <string.h> /* as through the BSP headers */
void Xil_Assert(const char8 *file, s32 line);
#define Xil_AssertVoid(e) do { if (!(e)) { Xil_Assert(__FILE__, __LINE__); return; } } while (0)
#define Xil_AssertNonvoid(e) do { if (!(e)) { Xil_Assert(__FILE__, __LINE__); return 0; } } while (0)
#define Xil_AssertVoidAlways() do { Xil_Assert(__FILE__, __LINE__); return; } while (0)
#define Xil_AssertNonvoidAlways() do { Xil_Assert(__FILE__, __LINE__); return 0; } while (0)
