#pragma once
#include "xil_types.h"
void urynq_rfdc_assert(const char *file, int line);
#define Xil_AssertNonvoid(e) do { if (!(e)) { urynq_rfdc_assert(__FILE__, __LINE__); return 0; } } while (0)
#define Xil_AssertVoid(e) do { if (!(e)) { urynq_rfdc_assert(__FILE__, __LINE__); return; } } while (0)
#define Xil_AssertVoidAlways() do { urynq_rfdc_assert(__FILE__, __LINE__); return; } while (0)
