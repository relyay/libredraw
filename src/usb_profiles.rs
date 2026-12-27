//! Shared by the unprivileged driver and the standalone system helper.
//! Opt in only after confirming the quirk and recording the mobile descriptor.
pub struct WindowsRequest {
    pub id: (u16, u16),
    pub product: &'static str,
    pub mobile_descriptor: &'static [u8],
}

pub const F7_ID: (u16, u16) = (0x0483, 0xa014);
pub const WINDOWS_REQUESTS: &[WindowsRequest] = &[WindowsRequest {
    id: F7_ID,
    product: "Parblo Intangbo S(F7)",
    mobile_descriptor: &[9, 4, 1, 0, 1, 3, 1, 2, 0, 9, 0x21, 0, 1, 0, 1, 0x22, 116, 0],
}];
