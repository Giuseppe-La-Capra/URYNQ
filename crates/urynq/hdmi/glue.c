/* What URYNQ needs around PYNQ's `hdmi_functions.c`: printing, assertions, the configuration tables
 * and detaching a subsystem from its PHY. */
#include <stdio.h>
#include <xv_hdmirxss.h>
#include <xv_hdmitxss.h>
#include <xvphy.h>

void urynq_hdmi_assertion(const char *file, int line);

u32 Xil_AssertStatus;

void Xil_Assert(const char8 *file, s32 line)
{
	urynq_hdmi_assertion(file, line);
}

/* As PYNQ's `xil_stubs.c`, to standard output. */
void xil_printf(const char *format, ...)
{
	va_list args;
	va_start(args, format);
	vprintf(format, args);
	va_end(args);
	fflush(0);
}

void print(const char *string)
{
	xil_printf("%s", string);
}

/* The tables of PYNQ's `*_g.c` files. Addresses only matter relative to each other: the
 * `*_new` functions move them to where the registers are mapped. */
#define RX_BASE 0x80000000
#define TX_BASE 0x80020000
#define VTC_OFFSET 0x10000
#define PHY_BASE 0x80060000
#define AXI_HZ 99999000

XVphy_Config XVphy_ConfigTable[] = {{
	.DeviceId = XPAR_VPHY_0_DEVICE_ID,
	.BaseAddr = PHY_BASE,
	.XcvrType = (XVphy_GtType)XPAR_VPHY_0_TRANSCEIVER,
	.TxChannels = 3,
	.RxChannels = 3,
	.TxProtocol = (XVphy_ProtocolType)1,
	.RxProtocol = (XVphy_ProtocolType)1,
	.TxRefClkSel = (XVphy_PllRefClkSelType)0,
	.RxRefClkSel = (XVphy_PllRefClkSelType)1,
	.TxSysPllClkSel = (XVphy_SysClkDataSelType)6,
	.RxSysPllClkSel = (XVphy_SysClkDataSelType)0,
	.DruIsPresent = 1,
	.DruRefClkSel = (XVphy_PllRefClkSelType)3,
	.Ppc = (XVidC_PixelsPerClock)2,
	.TxBufferBypass = 1,
	.HdmiFastSwitch = 1,
	.TransceiverWidth = 2,
	.ErrIrq = 0,
	.AxiLiteClkFreq = AXI_HZ,
	.DrpClkFreq = AXI_HZ,
	.UseGtAsTxTmdsClk = 0,
}};

XV_HdmiRx_Config XV_HdmiRx_ConfigTable[] = {{0, 0, AXI_HZ}};
XV_HdmiTx_Config XV_HdmiTx_ConfigTable[] = {{0, 0, AXI_HZ}};
XVtc_Config XVtc_ConfigTable[] = {{0, VTC_OFFSET}};

XV_HdmiRxSs_Config XV_HdmiRxSs_ConfigTable[] = {{
	.DeviceId = 0,
	.BaseAddress = RX_BASE,
	.HighAddress = RX_BASE + 0xFFFF,
	.Ppc = (XVidC_PixelsPerClock)2,
	.MaxBitsPerPixel = 8,
	.HdcpTimer = {0, 255, 0},
	.Hdcp14 = {0, 255, 0},
	.Hdcp22 = {0, 255, 0},
	.HdmiRx = {1, 0, RX_BASE},
}};

XV_HdmiTxSs_Config XV_HdmiTxSs_ConfigTable[] = {{
	.DeviceId = 0,
	.BaseAddress = TX_BASE,
	.HighAddress = TX_BASE + 0x1FFFF,
	.Ppc = (XVidC_PixelsPerClock)2,
	.MaxBitsPerPixel = 8,
	.LowResolutionSupp = 0,
	.YUV420Supp = 0,
	.AxiLiteClkFreq = AXI_HZ,
	.HdcpTimer = {0, 255, 0},
	.Hdcp14 = {0, 255, 0},
	.Hdcp22 = {0, 255, 0},
	.HdmiTx = {1, 0, TX_BASE},
	.Vtc = {1, 0, TX_BASE + VTC_OFFSET},
}};

/* PYNQ never frees a handle. Dropping one here must not leave the PHY calling back into it, and
 * `XVphy_SetHdmiCallback` does not take null. The PHY handle starts with its `XVphy`. */
static void ignore(void *reference)
{
	(void)reference;
}

void urynq_hdmi_detach_rx(void *phy)
{
	XVphy_SetHdmiCallback((XVphy *)phy, XVPHY_HDMI_HANDLER_RXINIT, (void *)ignore, phy);
	XVphy_SetHdmiCallback((XVphy *)phy, XVPHY_HDMI_HANDLER_RXREADY, (void *)ignore, phy);
}

void urynq_hdmi_detach_tx(void *phy)
{
	XVphy_SetHdmiCallback((XVphy *)phy, XVPHY_HDMI_HANDLER_TXINIT, (void *)ignore, phy);
}

/* The size of the C types that Rust relies on: a pointer must hold a register address. */
const unsigned long urynq_hdmi_sizes[] = {sizeof(UINTPTR), sizeof(((XVphy_Config *)0)->BaseAddr),
					  sizeof(((XV_HdmiRxSs_Config *)0)->BaseAddress),
					  sizeof(((XV_HdmiTxSs_Config *)0)->BaseAddress)};
