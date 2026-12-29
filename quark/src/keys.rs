//! Traduction des symboles clavier (keysyms X11 / XKB) en touches et texte.
//!
//! Partagé par les backends X11 et Wayland : chacun fournit le keysym effectif
//! (modificateurs et disposition déjà appliqués par le serveur X ou XKB), puis
//! ce module le convertit en [`Key`] ou en caractère, avec la composition des
//! touches mortes et les chiffres AZERTY pour les raccourcis.

use crate::ui::{Key, KeyPress};

pub const DEAD_GRAVE: u32 = 0xfe50;
pub const DEAD_ACUTE: u32 = 0xfe51;
pub const DEAD_CIRCUMFLEX: u32 = 0xfe52;
pub const DEAD_TILDE: u32 = 0xfe53;
pub const DEAD_DIAERESIS: u32 = 0xfe57;

/// Touches de contrôle et de navigation.
pub fn special_key(sym: u32) -> Option<Key> {
    match sym {
        0xff08 => Some(Key::Backspace),
        0xff09 => Some(Key::Tab),
        0xff0d | 0xff8d => Some(Key::Enter),
        0xff1b => Some(Key::Escape),
        0xff50 => Some(Key::Home),
        0xff57 => Some(Key::End),
        0xff55 => Some(Key::PageUp),
        0xff56 => Some(Key::PageDown),
        0xff51 => Some(Key::Left),
        0xff52 => Some(Key::Up),
        0xff53 => Some(Key::Right),
        0xff54 => Some(Key::Down),
        0xffff => Some(Key::Delete),
        0xffbe => Some(Key::F1),
        0xffbf => Some(Key::F2),
        0xffc0 => Some(Key::F3),
        0xffc1 => Some(Key::F4),
        0xffc2 => Some(Key::F5),
        0xffc3 => Some(Key::F6),
        0xffc4 => Some(Key::F7),
        0xffc5 => Some(Key::F8),
        0xffc6 => Some(Key::F9),
        0xffc7 => Some(Key::F10),
        0xffc8 => Some(Key::F11),
        0xffc9 => Some(Key::F12),
        0xff61 => Some(Key::Print),
        _ => None,
    }
}

pub fn is_dead(sym: u32) -> bool {
    matches!(
        sym,
        DEAD_GRAVE | DEAD_ACUTE | DEAD_CIRCUMFLEX | DEAD_TILDE | DEAD_DIAERESIS
    )
}

/// Caractère produit par un keysym (Latin-1, Unicode, pavé numérique,
/// cyrillique, ponctuation hors Latin-1).
pub fn char_for(sym: u32) -> Option<char> {
    if let Some(ch) = basic_char(sym) {
        return Some(ch);
    }
    if let Some(ch) = keypad_char(sym) {
        return Some(ch);
    }
    cyrillic_char(sym)
}

fn basic_char(sym: u32) -> Option<char> {
    match sym {
        0x20..=0x7e => char::from_u32(sym),
        0xa0 => Some(' '),
        0xa1..=0xff => {
            if sym == 0xad {
                None
            } else {
                char::from_u32(sym)
            }
        }
        0x0100_0000.. => char::from_u32(sym - 0x0100_0000).filter(|ch| !ch.is_control()),
        _ => None,
    }
}

fn keypad_char(sym: u32) -> Option<char> {
    match sym {
        0xffaa => Some('*'),
        0xffab => Some('+'),
        0xffac => Some(','),
        0xffad => Some('-'),
        0xffae => Some('.'),
        0xffaf => Some('/'),
        0xffb0 => Some('0'),
        0xffb1 => Some('1'),
        0xffb2 => Some('2'),
        0xffb3 => Some('3'),
        0xffb4 => Some('4'),
        0xffb5 => Some('5'),
        0xffb6 => Some('6'),
        0xffb7 => Some('7'),
        0xffb8 => Some('8'),
        0xffb9 => Some('9'),
        _ => None,
    }
}

/// Keysyms cyrilliques X11 (0x06a1 à 0x06ff) : l'ordre X11 n'est pas l'ordre
/// Unicode, chaque symbole a donc sa correspondance explicite.
fn cyrillic_char(sym: u32) -> Option<char> {
    const TABLE: &[(u32, char)] = &[
        (0x06a1, '\u{0452}'),
        (0x06a2, '\u{0453}'),
        (0x06a3, '\u{0451}'),
        (0x06a4, '\u{0454}'),
        (0x06a5, '\u{0455}'),
        (0x06a6, '\u{0456}'),
        (0x06a7, '\u{0457}'),
        (0x06a8, '\u{0458}'),
        (0x06a9, '\u{0459}'),
        (0x06aa, '\u{045a}'),
        (0x06ab, '\u{045b}'),
        (0x06ac, '\u{045c}'),
        (0x06ad, '\u{0491}'),
        (0x06ae, '\u{045e}'),
        (0x06af, '\u{045f}'),
        (0x06b0, '\u{2116}'),
        (0x06b1, '\u{0402}'),
        (0x06b2, '\u{0403}'),
        (0x06b3, '\u{0401}'),
        (0x06b4, '\u{0404}'),
        (0x06b5, '\u{0405}'),
        (0x06b6, '\u{0406}'),
        (0x06b7, '\u{0407}'),
        (0x06b8, '\u{0408}'),
        (0x06b9, '\u{0409}'),
        (0x06ba, '\u{040a}'),
        (0x06bb, '\u{040b}'),
        (0x06bc, '\u{040c}'),
        (0x06bd, '\u{0490}'),
        (0x06be, '\u{040e}'),
        (0x06bf, '\u{040f}'),
        (0x06c0, '\u{044e}'),
        (0x06c1, '\u{0430}'),
        (0x06c2, '\u{0431}'),
        (0x06c3, '\u{0446}'),
        (0x06c4, '\u{0434}'),
        (0x06c5, '\u{0435}'),
        (0x06c6, '\u{0444}'),
        (0x06c7, '\u{0433}'),
        (0x06c8, '\u{0445}'),
        (0x06c9, '\u{0438}'),
        (0x06ca, '\u{0439}'),
        (0x06cb, '\u{043a}'),
        (0x06cc, '\u{043b}'),
        (0x06cd, '\u{043c}'),
        (0x06ce, '\u{043d}'),
        (0x06cf, '\u{043e}'),
        (0x06d0, '\u{043f}'),
        (0x06d1, '\u{044f}'),
        (0x06d2, '\u{0440}'),
        (0x06d3, '\u{0441}'),
        (0x06d4, '\u{0442}'),
        (0x06d5, '\u{0443}'),
        (0x06d6, '\u{0436}'),
        (0x06d7, '\u{0432}'),
        (0x06d8, '\u{044c}'),
        (0x06d9, '\u{044b}'),
        (0x06da, '\u{0437}'),
        (0x06db, '\u{0448}'),
        (0x06dc, '\u{044d}'),
        (0x06dd, '\u{0449}'),
        (0x06de, '\u{0447}'),
        (0x06df, '\u{044a}'),
        (0x06e0, '\u{042e}'),
        (0x06e1, '\u{0410}'),
        (0x06e2, '\u{0411}'),
        (0x06e3, '\u{0426}'),
        (0x06e4, '\u{0414}'),
        (0x06e5, '\u{0415}'),
        (0x06e6, '\u{0424}'),
        (0x06e7, '\u{0413}'),
        (0x06e8, '\u{0425}'),
        (0x06e9, '\u{0418}'),
        (0x06ea, '\u{0419}'),
        (0x06eb, '\u{041a}'),
        (0x06ec, '\u{041b}'),
        (0x06ed, '\u{041c}'),
        (0x06ee, '\u{041d}'),
        (0x06ef, '\u{041e}'),
        (0x06f0, '\u{041f}'),
        (0x06f1, '\u{042f}'),
        (0x06f2, '\u{0420}'),
        (0x06f3, '\u{0421}'),
        (0x06f4, '\u{0422}'),
        (0x06f5, '\u{0423}'),
        (0x06f6, '\u{0416}'),
        (0x06f7, '\u{0412}'),
        (0x06f8, '\u{042c}'),
        (0x06f9, '\u{042b}'),
        (0x06fa, '\u{0417}'),
        (0x06fb, '\u{0428}'),
        (0x06fc, '\u{042d}'),
        (0x06fd, '\u{0429}'),
        (0x06fe, '\u{0427}'),
        (0x06ff, '\u{042a}'),
    ];
    TABLE
        .binary_search_by_key(&sym, |(code, _)| *code)
        .ok()
        .map(|index| TABLE[index].1)
}

/// Clavier AZERTY : les chiffres non majusculés donnent leur symbole de la
/// rangée (`&`, `é`, `"`, `'`, `(`, `-`, `è`, `_`, `ç`, `à`). Les raccourcis
/// Ctrl+chiffre doivent fonctionner quand même.
pub fn azerty_digit(ch: char) -> Option<char> {
    match ch {
        '&' => Some('1'),
        'é' => Some('2'),
        '"' => Some('3'),
        '\'' => Some('4'),
        '(' => Some('5'),
        '-' => Some('6'),
        'è' => Some('7'),
        '_' => Some('8'),
        'ç' => Some('9'),
        'à' => Some('0'),
        _ => None,
    }
}

/// Compose une touche morte avec le caractère suivant.
pub fn dead_compose(dead: u32, ch: char) -> Option<char> {
    let table: &[(char, char)] = match dead {
        DEAD_GRAVE => &[
            ('a', 'à'),
            ('e', 'è'),
            ('i', 'ì'),
            ('o', 'ò'),
            ('u', 'ù'),
            ('A', 'À'),
            ('E', 'È'),
            ('I', 'Ì'),
            ('O', 'Ò'),
            ('U', 'Ù'),
        ],
        DEAD_ACUTE => &[
            ('a', 'á'),
            ('e', 'é'),
            ('i', 'í'),
            ('o', 'ó'),
            ('u', 'ú'),
            ('y', 'ý'),
            ('c', 'ć'),
            ('n', 'ń'),
            ('s', 'ś'),
            ('z', 'ź'),
            ('A', 'Á'),
            ('E', 'É'),
            ('I', 'Í'),
            ('O', 'Ó'),
            ('U', 'Ú'),
            ('Y', 'Ý'),
            ('C', 'Ć'),
            ('N', 'Ń'),
            ('S', 'Ś'),
            ('Z', 'Ź'),
        ],
        DEAD_CIRCUMFLEX => &[
            ('a', 'â'),
            ('e', 'ê'),
            ('i', 'î'),
            ('o', 'ô'),
            ('u', 'û'),
            ('A', 'Â'),
            ('E', 'Ê'),
            ('I', 'Î'),
            ('O', 'Ô'),
            ('U', 'Û'),
        ],
        DEAD_TILDE => &[
            ('a', 'ã'),
            ('n', 'ñ'),
            ('o', 'õ'),
            ('A', 'Ã'),
            ('N', 'Ñ'),
            ('O', 'Õ'),
        ],
        DEAD_DIAERESIS => &[
            ('a', 'ä'),
            ('e', 'ë'),
            ('i', 'ï'),
            ('o', 'ö'),
            ('u', 'ü'),
            ('y', 'ÿ'),
            ('A', 'Ä'),
            ('E', 'Ë'),
            ('I', 'Ï'),
            ('O', 'Ö'),
            ('U', 'Ü'),
            ('Y', 'Ÿ'),
        ],
        _ => &[],
    };
    table
        .iter()
        .find(|(source, _)| *source == ch)
        .map(|(_, result)| *result)
}

/// Symbole produit par une touche morte seule suivie d'une espace.
pub fn dead_spacing(dead: u32) -> Option<char> {
    match dead {
        DEAD_GRAVE => Some('`'),
        DEAD_ACUTE => Some('´'),
        DEAD_CIRCUMFLEX => Some('^'),
        DEAD_TILDE => Some('~'),
        DEAD_DIAERESIS => Some('¨'),
        _ => None,
    }
}

/// Raccourci clavier global ou dans l'application (capture d'écran).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shortcut {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub key: ShortcutKey,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShortcutKey {
    Function(u8),
    Print,
    Named(Key),
    Char(char),
}

fn named_key(token: &str) -> Option<ShortcutKey> {
    let lower = token.to_lowercase();
    let named = match lower.as_str() {
        "print" | "printscreen" | "impr. écran" | "impr. ecran" | "impr.ecran" | "impr écran"
        | "imprécran" => Some(ShortcutKey::Print),
        "space" | "espace" => Some(ShortcutKey::Named(Key::Char(' '))),
        "backspace" | "retour arrière" | "retour arriere" => {
            Some(ShortcutKey::Named(Key::Backspace))
        }
        "tab" | "tabulation" => Some(ShortcutKey::Named(Key::Tab)),
        "enter" | "return" | "entrée" | "entree" => Some(ShortcutKey::Named(Key::Enter)),
        "escape" | "esc" | "échap" | "echap" => Some(ShortcutKey::Named(Key::Escape)),
        "home" | "début" | "debut" => Some(ShortcutKey::Named(Key::Home)),
        "end" | "fin" => Some(ShortcutKey::Named(Key::End)),
        "pageup" => Some(ShortcutKey::Named(Key::PageUp)),
        "pagedown" => Some(ShortcutKey::Named(Key::PageDown)),
        "delete" | "suppr" | "supprime" => Some(ShortcutKey::Named(Key::Delete)),
        "left" | "gauche" => Some(ShortcutKey::Named(Key::Left)),
        "right" | "droite" => Some(ShortcutKey::Named(Key::Right)),
        "up" | "haut" => Some(ShortcutKey::Named(Key::Up)),
        "down" | "bas" => Some(ShortcutKey::Named(Key::Down)),
        _ => None,
    };
    if named.is_some() {
        return named;
    }
    if let Some(rest) = lower.strip_prefix('f')
        && let Ok(number) = rest.parse::<u8>()
        && (1..=12).contains(&number)
    {
        return Some(ShortcutKey::Function(number));
    }
    let mut chars = token.chars();
    let (first, rest) = (chars.next()?, chars.next());
    if rest.is_none() && !first.is_control() {
        return Some(ShortcutKey::Char(first));
    }
    None
}

/// Analyse un raccourci textuel : « F12 », « Ctrl+Shift+S », « Impr. écran »…
/// Renvoie `None` si la spécification est vide ou invalide.
pub fn parse_shortcut(spec: &str) -> Option<Shortcut> {
    let normalized = spec
        .trim()
        .replace("Retour arrière", "Backspace")
        .replace("Retour arriere", "Backspace")
        .replace("Maj", "Shift");
    if normalized.is_empty() {
        return None;
    }
    let mut ctrl = false;
    let mut alt = false;
    let mut shift = false;
    let parts: Vec<&str> = normalized.split('+').map(str::trim).collect();
    let (key_token, modifiers) = parts.split_last()?;
    if key_token.is_empty() {
        return None;
    }
    for modifier in modifiers {
        match modifier.to_lowercase().as_str() {
            "ctrl" | "control" | "contrôle" | "controle" => ctrl = true,
            "alt" | "option" => alt = true,
            "shift" | "maj" => shift = true,
            "" => return None,
            _ => return None,
        }
    }
    Some(Shortcut {
        ctrl,
        alt,
        shift,
        key: named_key(key_token)?,
    })
}

/// Vrai si l'appui clavier correspond au raccourci. Le modificateur Maj n'est
/// visible que par la casse du caractère produit ; les autres touches ne
/// peuvent pas le distinguer avec [`KeyPress`].
pub fn shortcut_matches(press: &KeyPress, shortcut: &Shortcut) -> bool {
    if press.ctrl != shortcut.ctrl || press.alt != shortcut.alt {
        return false;
    }
    match (shortcut.key, &press.key) {
        (ShortcutKey::Function(number), key) => function_number(*key) == Some(number),
        (ShortcutKey::Print, Key::Print) => true,
        (ShortcutKey::Named(expected), actual) => *actual == expected,
        (ShortcutKey::Char(expected), Key::Char(actual)) => {
            if expected.is_ascii_alphabetic() {
                if shortcut.shift || expected.is_uppercase() {
                    *actual == expected.to_ascii_uppercase()
                } else {
                    *actual == expected.to_ascii_lowercase()
                }
            } else {
                *actual == expected
            }
        }
        _ => false,
    }
}

fn function_number(key: Key) -> Option<u8> {
    Some(match key {
        Key::F1 => 1,
        Key::F2 => 2,
        Key::F3 => 3,
        Key::F4 => 4,
        Key::F5 => 5,
        Key::F6 => 6,
        Key::F7 => 7,
        Key::F8 => 8,
        Key::F9 => 9,
        Key::F10 => 10,
        Key::F11 => 11,
        Key::F12 => 12,
        _ => return None,
    })
}

/// Keysym X11 d'un raccourci (pour la capture globale XGrabKey).
pub fn shortcut_keysym(shortcut: &Shortcut) -> Option<u32> {
    Some(match shortcut.key {
        ShortcutKey::Function(number) => 0xffbe + u32::from(number.saturating_sub(1)),
        ShortcutKey::Print => 0xff61,
        ShortcutKey::Named(Key::Char(' ')) => 0x20,
        ShortcutKey::Named(Key::Backspace) => 0xff08,
        ShortcutKey::Named(Key::Tab) => 0xff09,
        ShortcutKey::Named(Key::Enter) => 0xff0d,
        ShortcutKey::Named(Key::Escape) => 0xff1b,
        ShortcutKey::Named(Key::Home) => 0xff50,
        ShortcutKey::Named(Key::End) => 0xff57,
        ShortcutKey::Named(Key::PageUp) => 0xff55,
        ShortcutKey::Named(Key::PageDown) => 0xff56,
        ShortcutKey::Named(Key::Left) => 0xff51,
        ShortcutKey::Named(Key::Up) => 0xff52,
        ShortcutKey::Named(Key::Right) => 0xff53,
        ShortcutKey::Named(Key::Down) => 0xff54,
        ShortcutKey::Named(Key::Delete) => 0xffff,
        ShortcutKey::Named(_) => return None,
        ShortcutKey::Char(ch) => {
            if ch.is_ascii() {
                u32::from(ch)
            } else {
                return None;
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_cyrillique_est_traduit() {
        assert_eq!(char_for(0x06c1), Some('а'));
        assert_eq!(char_for(0x06d1), Some('я'));
        assert_eq!(char_for(0x06e1), Some('А'));
        assert_eq!(char_for(0x06a3), Some('ё'));
        assert_eq!(char_for(0x06b3), Some('Ё'));
    }

    #[test]
    fn les_touches_de_controle_sont_reconnues() {
        assert_eq!(special_key(0xff1b), Some(Key::Escape));
        assert_eq!(special_key(0xffc9), Some(Key::F12));
        assert_eq!(special_key(0x61), None);
    }

    #[test]
    fn les_chiffres_azerty_donnent_les_chiffres() {
        assert_eq!(azerty_digit('&'), Some('1'));
        assert_eq!(azerty_digit('é'), Some('2'));
        assert_eq!(azerty_digit('à'), Some('0'));
        assert_eq!(azerty_digit('a'), None);
    }

    #[test]
    fn les_touches_mortes_se_composent() {
        assert_eq!(dead_compose(DEAD_CIRCUMFLEX, 'e'), Some('ê'));
        assert_eq!(dead_compose(DEAD_DIAERESIS, 'U'), Some('Ü'));
        assert_eq!(dead_spacing(DEAD_GRAVE), Some('`'));
    }

    #[test]
    fn raccourci_f12_et_modificateurs() {
        let f12 = parse_shortcut("F12").unwrap();
        assert!(!f12.ctrl && !f12.alt && !f12.shift);
        assert_eq!(f12.key, ShortcutKey::Function(12));
        let press = KeyPress {
            key: Key::F12,
            ctrl: false,
            alt: false,
            shift: false,
        };
        assert!(shortcut_matches(&press, &f12));
        let combined = parse_shortcut("Ctrl+Maj+S").unwrap();
        assert!(combined.ctrl && combined.shift && !combined.alt);
        assert_eq!(combined.key, ShortcutKey::Char('S'));
        let ctrl_s = KeyPress {
            key: Key::Char('s'),
            ctrl: true,
            alt: false,
            shift: false,
        };
        assert!(!shortcut_matches(&ctrl_s, &combined));
        let ctrl_shift_s = KeyPress {
            key: Key::Char('S'),
            ctrl: true,
            alt: false,
            shift: true,
        };
        assert!(shortcut_matches(&ctrl_shift_s, &combined));
        assert_eq!(shortcut_keysym(&combined), Some(u32::from('S')));
        assert_eq!(shortcut_keysym(&f12), Some(0xffc9));
    }

    #[test]
    fn raccourci_impression_ecran_et_invalide() {
        let print = parse_shortcut("Impr. écran").unwrap();
        assert_eq!(print.key, ShortcutKey::Print);
        assert_eq!(shortcut_keysym(&print), Some(0xff61));
        assert!(parse_shortcut("").is_none());
        assert!(parse_shortcut("Hyper+F12").is_none());
        assert!(parse_shortcut("F13").is_none());
        assert!(parse_shortcut("Ctrl+").is_none());
    }
}
