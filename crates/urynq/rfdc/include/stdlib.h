/* The parts of the C library that the RFdc driver uses; Rust links the library itself. */
#pragma once
#include <stddef.h>
void *malloc(size_t size);
void free(void *ptr);
int abs(int value);
