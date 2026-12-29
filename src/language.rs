// SPDX-License-Identifier: GPL-3.0-only
// Windows LANGID uses its low ten bits for the primary language.
pub fn system_english() -> bool {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetUserDefaultUILanguage() -> u16;
    }
    // SAFETY: the Win32 getter takes no arguments and returns a LANGID.
    let lang = unsafe { GetUserDefaultUILanguage() };
    lang & 0x03ff != 0x04
}
