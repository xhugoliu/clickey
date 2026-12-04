use std::str::FromStr;

pub(crate) use keyboard_types::Code;
pub(crate) use keyboard_types::Modifiers;

#[derive(Clone, Copy)]
pub(crate) struct Shortcut {
    pub(crate) key: Code,
    pub(crate) mods: Modifiers,
}

impl Shortcut {
    pub(crate) fn id(self) -> u32 {
        (self.mods.bits() << 16) | self.key as u32
    }
}

impl FromStr for Shortcut {
    type Err = ();

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let mut tokens = value.split('+');
        let key = tokens.next_back().and_then(parse_key).ok_or(())?;
        let mut mods = Modifiers::empty();
        for token in tokens {
            mods |= match token.trim().to_ascii_lowercase().as_str() {
                "control" | "ctrl" | "commandorcontrol" | "commandorctrl" | "cmdorcontrol"
                | "cmdorctrl" => Modifiers::CONTROL,
                "alt" | "option" => Modifiers::ALT,
                "shift" => Modifiers::SHIFT,
                "super" | "cmd" | "command" => Modifiers::SUPER,
                _ => return Err(()),
            };
        }
        Ok(Self { key, mods })
    }
}

fn parse_key(value: &str) -> Option<Code> {
    let lower = value.trim().to_ascii_lowercase();
    let key = lower.as_str();
    let letter = key.strip_prefix("key").unwrap_or(key);
    if letter.len() == 1 && letter.as_bytes()[0].is_ascii_alphabetic() {
        return format!("Key{}", letter.to_ascii_uppercase()).parse().ok();
    }

    let digit = key.strip_prefix("digit").unwrap_or(key);
    if digit.len() == 1 && digit.as_bytes()[0].is_ascii_digit() {
        return format!("Digit{digit}").parse().ok();
    }
    if let Some(function_number) = key.strip_prefix('f') {
        let function = format!("F{function_number}").parse::<Code>().ok()?;
        return (function_number.parse::<u8>().ok()? <= 24).then_some(function);
    }

    let canonical = match key {
        "`" | "backquote" => "Backquote",
        "\\" | "backslash" => "Backslash",
        "[" | "bracketleft" => "BracketLeft",
        "]" | "bracketright" => "BracketRight",
        "," | "comma" => "Comma",
        "=" | "equal" => "Equal",
        "-" | "minus" => "Minus",
        "." | "period" => "Period",
        "'" | "quote" => "Quote",
        ";" | "semicolon" => "Semicolon",
        "/" | "slash" => "Slash",
        "esc" | "escape" => "Escape",
        "pause" | "pausebreak" => "Pause",
        "backspace" => "Backspace",
        "capslock" => "CapsLock",
        "enter" => "Enter",
        "space" => "Space",
        "tab" => "Tab",
        "delete" => "Delete",
        "end" => "End",
        "home" => "Home",
        "insert" => "Insert",
        "pagedown" => "PageDown",
        "pageup" => "PageUp",
        "printscreen" => "PrintScreen",
        "scrolllock" => "ScrollLock",
        "down" | "arrowdown" => "ArrowDown",
        "left" | "arrowleft" => "ArrowLeft",
        "right" | "arrowright" => "ArrowRight",
        "up" | "arrowup" => "ArrowUp",
        "numlock" => "NumLock",
        "audiovolumedown" | "volumedown" => "AudioVolumeDown",
        "audiovolumeup" | "volumeup" => "AudioVolumeUp",
        "audiovolumemute" | "volumemute" => "AudioVolumeMute",
        "mediaplay" => "MediaPlay",
        "mediapause" => "MediaPause",
        "mediaplaypause" => "MediaPlayPause",
        "mediastop" => "MediaStop",
        "mediatracknext" => "MediaTrackNext",
        "mediatrackprev" | "mediatrackprevious" => "MediaTrackPrevious",
        _ => return parse_numpad_key(key),
    };
    canonical.parse().ok()
}

fn parse_numpad_key(key: &str) -> Option<Code> {
    let suffix = key
        .strip_prefix("numpad")
        .or_else(|| key.strip_prefix("num"))?;
    let canonical = match suffix {
        "add" | "plus" => "Add",
        "decimal" => "Decimal",
        "divide" => "Divide",
        "enter" => "Enter",
        "equal" => "Equal",
        "multiply" => "Multiply",
        "subtract" => "Subtract",
        digit if digit.len() == 1 && digit.as_bytes()[0].is_ascii_digit() => digit,
        _ => return None,
    };
    format!("Numpad{canonical}").parse().ok()
}
