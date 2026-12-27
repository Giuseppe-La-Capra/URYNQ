/* What URYNQ needs around the RFdc driver: logging, assertions and one instance per IP. */
#include <stdarg.h>
#include "xrfdc.h"

int vsnprintf(char *buffer, size_t size, const char *format, va_list args);
void urynq_rfdc_message(int level, const char *message);

void urynq_rfdc_log(enum metal_log_level level, const char *format, ...)
{
	char message[512];
	va_list args;
	va_start(args, format);
	vsnprintf(message, sizeof(message), format, args);
	va_end(args);
	urynq_rfdc_message((int)level, message);
}

void urynq_rfdc_assert(const char *file, int line)
{
	urynq_rfdc_log(METAL_LOG_ERROR, "assertion failed at %s:%d", file, line);
}

/* Sizes of the structures that Rust mirrors, so that it can check its own. */
#include "sizes.h"
size_t urynq_rfdc_sizes[] = { URYNQ_RFDC_STRUCTS };

XRFdc *urynq_rfdc_new(void *registers, XRFdc_Config *config)
{
	XRFdc *rfdc = malloc(sizeof(XRFdc));
	struct metal_io_region *io = malloc(sizeof(struct metal_io_region));
	if (rfdc == NULL || io == NULL) {
		free(rfdc);
		free(io);
		return NULL;
	}
	memset(rfdc, 0, sizeof(XRFdc));
	io->virt = registers;
	rfdc->io = io;
	if (XRFdc_CfgInitialize(rfdc, config) != XRFDC_SUCCESS) {
		free(io);
		free(rfdc);
		return NULL;
	}
	return rfdc;
}

void urynq_rfdc_free(XRFdc *rfdc)
{
	free(rfdc->io);
	free(rfdc);
}
