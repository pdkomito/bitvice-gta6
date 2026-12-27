//! Game actions that stay disabled while a screen of the mod is open (the list from VISE's screen kit).

pub const PHONE: u32 = 0x4CF8_71D0;

/// INPUT_GAME_MENU_UP, DOWN, LEFT and RIGHT: with the app open on the phone, they would move the highlight of the home
/// screen underneath, and the app would close with another icon highlighted.
pub const ARROWS: [u32; 4] = [0x911C_B09E, 0x4403_F97F, 0xAD7F_CC5B, 0x65F9_EC5B];

#[rustfmt::skip]
pub const DISABLE: [u32; 40] = [
    0x4CF871D0, 0x0F39B3D4, 0x972F8D1E, 0xE8342FF2, 0x580C4473, 0xF1301666, 0xAC4BD4F1, 0xD9D0E1C0,
    0x8FFC75D6, 0xCEFD9220, 0x07CE1E61, 0xF84FA74F, 0xB2F377E8, 0xE30CD707, 0xDE794E3E, 0xDB096B85,
    0x06052D11, 0x7DCA9C75, 0xB73BCA77, 0xF19BE385, 0x9469BE68, 0xCEE12B50, 0xD0842EDF, 0xF78D7337,
    0x7F8D09B8, 0x9959A6F0, 0xF8982F00, 0xF63A17F9, 0x26A18F47, 0x09A92B8B, 0xF6BB7378, 0x424BD2D2,
    0xFEFAB9B4, 0x63A0D258, 0x65D24C98, 0x22E0F7E7, 0x9785CE13, 0x889A626F, 0x4D8FB4C1, 0xFDA83190,
];
