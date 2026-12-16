//! The icon inside the Windows program: `build.rs` turns assets/icon/sonostune.ico into a resource file with this code.
//! Windows is the only place the result is used, but the code runs anywhere, so it is tested here.

#[path = "../build_support/icon_res.rs"]
mod icon_res;

use icon_res::res_from_ico;

const ICO: &[u8] = include_bytes!("../assets/icon/sonostune.ico");

fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}
fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// One resource of a .res file: (kind, id, data).
fn resources(res: &[u8]) -> Vec<(u16, u16, Vec<u8>)> {
    let mut at = 0;
    let mut found = Vec::new();
    while at < res.len() {
        assert_eq!(at % 4, 0, "every resource starts on a 4 byte boundary");
        let data_len = u32_at(res, at) as usize;
        assert_eq!(u32_at(res, at + 4), 32, "header size");
        assert_eq!(u16_at(res, at + 8), 0xFFFF, "the type is a number");
        assert_eq!(u16_at(res, at + 12), 0xFFFF, "the name is a number");
        let (kind, id) = (u16_at(res, at + 10), u16_at(res, at + 14));
        let data = res[at + 32..at + 32 + data_len].to_vec();
        found.push((kind, id, data));
        at += 32 + data_len;
        at += (4 - at % 4) % 4;
    }
    assert_eq!(at, res.len(), "no bytes left over");
    found
}

/// An icon file with the given picture sizes, each picture the bytes `[n; n]` so a mix-up shows.
fn ico_with(sizes: &[u8]) -> Vec<u8> {
    let mut ico = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut offset = 6 + 16 * sizes.len();
    for &n in sizes {
        ico.extend_from_slice(&[n, n, 0, 0, 1, 0, 32, 0]);
        ico.extend_from_slice(&(n as u32).to_le_bytes());
        ico.extend_from_slice(&(offset as u32).to_le_bytes());
        offset += n as usize;
    }
    for &n in sizes {
        ico.extend(std::iter::repeat_n(n, n as usize));
    }
    ico
}

#[test]
fn starts_with_the_empty_resource_and_lists_every_picture_once() {
    let res = res_from_ico(&ico_with(&[16, 32, 7])).unwrap();
    assert_eq!(&res[..32], &[0, 0, 0, 0, 32, 0, 0, 0, 0xFF, 0xFF, 0, 0, 0xFF, 0xFF, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    let all = resources(&res);
    let kinds: Vec<(u16, u16)> = all.iter().map(|r| (r.0, r.1)).collect();
    assert_eq!(kinds, vec![(0, 0), (3, 1), (3, 2), (3, 3), (14, 1)]);
}

#[test]
fn each_picture_is_copied_whole_to_its_own_resource() {
    let all = resources(&res_from_ico(&ico_with(&[16, 32, 7])).unwrap());
    assert_eq!(all[1].2, vec![16u8; 16]);
    assert_eq!(all[2].2, vec![32u8; 32]);
    // 7 bytes: the padding after it is not part of the data
    assert_eq!(all[3].2, vec![7u8; 7]);
}

#[test]
fn the_group_points_at_the_pictures_by_id() {
    let all = resources(&res_from_ico(&ico_with(&[16, 32])).unwrap());
    let group = &all[3].2;
    assert_eq!(group.len(), 6 + 14 * 2);
    assert_eq!((u16_at(group, 0), u16_at(group, 2), u16_at(group, 4)), (0, 1, 2));
    for (i, n) in [16u8, 32].into_iter().enumerate() {
        let e = &group[6 + 14 * i..6 + 14 * (i + 1)];
        assert_eq!((e[0], e[1]), (n, n), "width and height");
        assert_eq!((u16_at(e, 4), u16_at(e, 6)), (1, 32), "planes and bits per pixel");
        assert_eq!(u32_at(e, 8), n as u32, "size of the picture");
        assert_eq!(u16_at(e, 12), (i + 1) as u16, "the id of its RT_ICON resource");
    }
}

#[test]
fn the_real_icon_has_every_size_and_survives_the_conversion() {
    let res = res_from_ico(ICO).unwrap();
    let all = resources(&res);
    let group = &all.last().unwrap().2;
    let count = u16_at(group, 4) as usize;
    let sizes: Vec<u8> = (0..count).map(|i| group[6 + 14 * i]).collect();
    // 0 means 256
    assert_eq!(sizes, vec![16, 24, 32, 48, 0]);
    assert_eq!(all.len(), count + 2);
    for (i, r) in all[1..=count].iter().enumerate() {
        assert_eq!(r.2.len() as u32, u32_at(group, 6 + 14 * i + 8));
        // the pictures are PNGs
        assert_eq!(&r.2[1..4], b"PNG");
    }
}

#[test]
fn files_that_are_not_icons_are_refused() {
    assert!(res_from_ico(&[]).is_err(), "empty");
    assert!(res_from_ico(&[0, 0, 1]).is_err(), "cut off in the header");
    assert!(res_from_ico(&[0, 0, 2, 0, 1, 0]).is_err(), "a cursor file, not an icon");
    assert!(res_from_ico(&[0, 0, 1, 0, 0, 0]).is_err(), "no pictures");
    let mut cut = ico_with(&[16, 32]);
    cut.truncate(cut.len() - 1);
    assert!(res_from_ico(&cut).is_err(), "the last picture is cut off");
    let mut no_directory = ico_with(&[16, 32]);
    no_directory.truncate(6 + 16);
    assert!(res_from_ico(&no_directory).is_err(), "the directory is cut off");
    let mut empty_picture = ico_with(&[16]);
    empty_picture[6 + 8..6 + 12].copy_from_slice(&0u32.to_le_bytes());
    assert!(res_from_ico(&empty_picture).is_err(), "a picture of no bytes");
    let mut far = ico_with(&[16]);
    far[6 + 12..6 + 16].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(res_from_ico(&far).is_err(), "an offset beyond the file, which must not overflow");
}

#[test]
fn a_file_with_a_reserved_word_that_is_not_zero_is_refused() {
    let mut ico = ico_with(&[16]);
    ico[0] = 1;
    assert!(res_from_ico(&ico).is_err(), "the first word of an icon file is zero");
    let mut ico = ico_with(&[16]);
    ico[2] = 0;
    assert!(res_from_ico(&ico).is_err(), "type 0 is not an icon either");
    let mut ico = ico_with(&[16]);
    ico[3] = 1;
    assert!(res_from_ico(&ico).is_err(), "the type is a whole word: 0x0101 is not 1");
}

#[test]
fn every_resource_has_the_flags_and_the_language_the_resource_compiler_gives_an_icon() {
    let res = res_from_ico(&ico_with(&[16, 32, 7])).unwrap();
    let mut at = 0;
    let mut seen = 0;
    while at < res.len() {
        let data_len = u32_at(&res, at) as usize;
        let (flags, language) = (u16_at(&res, at + 20), u16_at(&res, at + 22));
        if seen == 0 {
            // the empty resource every .res file starts with has neither flags nor a language
            assert_eq!((data_len, flags, language), (0, 0, 0));
        } else {
            // movable, pure and discardable (0x1030), English (United States) (0x0409)
            assert_eq!((flags, language), (0x1030, 0x0409), "resource {seen}");
        }
        // data version, version and characteristics are always zero
        assert_eq!((u32_at(&res, at + 16), u32_at(&res, at + 24), u32_at(&res, at + 28)), (0, 0, 0), "resource {seen}");
        at += 32 + data_len;
        at += (4 - at % 4) % 4;
        seen += 1;
    }
    assert_eq!(seen, 5, "the empty one, three pictures and the group");
}
