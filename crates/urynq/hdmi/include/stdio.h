/* The parts of the C library that the HDMI drivers use; Rust links the library itself. */
#pragma once
#include <stdarg.h>
#include <stddef.h>
int printf(const char *format, ...);
int vprintf(const char *format, va_list args);
int sprintf(char *buffer, const char *format, ...);
int snprintf(char *buffer, size_t size, const char *format, ...);
int fflush(void *stream);
