//! Comparing names the way a person types them: capital letters and accents don't matter, so `cafe` finds `Café` and `strasse` finds
//! `Straße`. Only Latin letters are folded (the ones in European names); other scripts are only lowercased.

/// `text` in small letters without accents: the letters that carry one give their plain letter, a few give the letters people type
/// for them (`ß` is `ss`, `æ` is `ae`, `œ` is `oe`), and combining accents are dropped.
pub fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars().flat_map(char::to_lowercase) {
        match c {
            // combining accents, for text that has the accent as a mark of its own
            '\u{0300}'..='\u{036F}' => {}
            'à'..='å' | 'ā' | 'ă' | 'ą' => out.push('a'),
            'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => out.push('c'),
            'ď' | 'đ' | 'ð' => out.push('d'),
            'è'..='ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => out.push('e'),
            'ĝ' | 'ğ' | 'ġ' | 'ģ' => out.push('g'),
            'ĥ' | 'ħ' => out.push('h'),
            'ì'..='ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => out.push('i'),
            'ĵ' => out.push('j'),
            'ķ' => out.push('k'),
            'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => out.push('l'),
            'ñ' | 'ń' | 'ņ' | 'ň' => out.push('n'),
            'ò'..='ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => out.push('o'),
            'ŕ' | 'ŗ' | 'ř' => out.push('r'),
            'ś' | 'ŝ' | 'ş' | 'š' => out.push('s'),
            'ţ' | 'ť' | 'ŧ' => out.push('t'),
            'ù'..='ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => out.push('u'),
            'ŵ' => out.push('w'),
            'ý' | 'ÿ' | 'ŷ' => out.push('y'),
            'ź' | 'ż' | 'ž' => out.push('z'),
            'ß' => out.push_str("ss"),
            'æ' => out.push_str("ae"),
            'œ' => out.push_str("oe"),
            'þ' => out.push_str("th"),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::fold;

    #[test]
    fn capitals_and_accents_do_not_matter() {
        assert_eq!(fold("Café Del Mar"), "cafe del mar");
        assert_eq!(fold("CAFÉ"), fold("cafe"));
        assert_eq!(fold("Beyoncé, Björk, Sinéad O'Connor, Mötley Crüe, Motörhead"), "beyonce, bjork, sinead o'connor, motley crue, motorhead");
        assert_eq!(fold("Zażółć gęślą jaźń, Łódź"), "zazolc gesla jazn, lodz");
        assert_eq!(fold("Dvořák, Škoda, Çalgı, Ångström, Świętokrzyska"), "dvorak, skoda, calgi, angstrom, swietokrzyska");
    }

    #[test]
    fn letters_that_are_typed_as_two_become_two() {
        assert_eq!(fold("Straße"), "strasse");
        assert_eq!(fold("Æon Œuvre Ørsted"), "aeon oeuvre orsted");
    }

    #[test]
    fn an_accent_that_is_a_mark_of_its_own_is_dropped() {
        // "e" followed by a combining acute accent, as some files and speakers spell it
        assert_eq!(fold("Cafe\u{0301}"), "cafe");
        assert_eq!(fold("a\u{0308}\u{0323}b"), "ab");
    }

    #[test]
    fn what_is_not_a_latin_letter_is_kept_and_only_lowercased() {
        assert_eq!(fold("Привет 日本 123 !?"), "привет 日本 123 !?");
        assert_eq!(fold(""), "");
    }
}
