//! The fonts the score and the ribbon are drawn with, inside the extension: nothing is installed for the user
//! (score_mac.m makes CoreText's fonts of them; a copy the user has installed isn't used).

static FONTS: [&[u8]; 7] = [
    score_core::export::LELAND,
    score_core::export::LELAND_TEXT,
    include_bytes!("../../../assets/fonts/lucide.ttf"),
    score_core::export::EDWIN[0],
    score_core::export::EDWIN[1],
    score_core::export::EDWIN[2],
    score_core::export::EDWIN[3],
];

/// font file `i` and its length; null after the last
#[no_mangle]
pub unsafe extern "C" fn score_mac_font(i: usize, len: *mut usize) -> *const u8 {
    let Some(f) = FONTS.get(i) else { return std::ptr::null() };
    if !len.is_null() { *len = f.len() }
    f.as_ptr()
}
