#![cfg(all(windows, feature = "live"))]

use std::io::{Read, Seek, SeekFrom};

// Check the linked executable without opening a desktop profile.
#[test]
fn connected_binary_uses_the_expected_windows_subsystem() {
    let mut image = std::fs::File::open(env!("CARGO_BIN_EXE_kubecmdr-gpui")).unwrap();
    let mut header = [0; 64];
    image.read_exact(&mut header).unwrap();
    assert_eq!(&header[..2], b"MZ");
    let offset = u32::from_le_bytes(header[60..64].try_into().unwrap());
    image.seek(SeekFrom::Start(offset.into())).unwrap();
    let mut pe = [0; 94];
    image.read_exact(&mut pe).unwrap();
    assert_eq!(&pe[..4], b"PE\0\0");
    // Signature and COFF header occupy 24 bytes. Subsystem is at byte
    // 68 of the optional header in both PE32 and PE32+.
    let subsystem = u16::from_le_bytes([pe[92], pe[93]]);
    const WINDOWS_GUI: u16 = 2;
    const WINDOWS_CONSOLE: u16 = 3;
    assert_eq!(
        subsystem,
        if cfg!(debug_assertions) {
            WINDOWS_CONSOLE
        } else {
            WINDOWS_GUI
        }
    );
}
