/* The values of PYNQ's `common/aarch64/xparameters.h` that the HDMI drivers use. PYNQ's library is
 * built for this one configuration (the ZCU104 base overlay), whatever the design. */
#pragma once
#define XPAR_XVPHY_NUM_INSTANCES 1
#define XPAR_XVTC_NUM_INSTANCES 1
#define XPAR_XV_HDMIRX_NUM_INSTANCES 1
#define XPAR_XV_HDMIRXSS_NUM_INSTANCES 1
#define XPAR_XV_HDMITX_NUM_INSTANCES 1
#define XPAR_XV_HDMITXSS_NUM_INSTANCES 1
#define XPAR_VPHY_0_DEVICE_ID 0
#define XPAR_VPHY_0_TRANSCEIVER 5 /* GTHE4 */
#define XPAR_XV_HDMIRX_0_DEVICE_ID 0
#define XPAR_XV_HDMITX_0_DEVICE_ID 0
