pub fn available() -> bool {
    std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() && std::env::var_os("WAYLAND_DISPLAY").is_some()
}

pub fn status(binding: &str, _allow_hyprland: Option<bool>) -> (bool, &'static str) {
    if binding == "off" {
        (false, "Global shortcut disabled.")
    } else {
        (false, "Hyprland global shortcut is not verified. Use the tray or window controls.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn consent_and_repeated_configuration_cannot_enable_unverified_shortcut() {
        for binding in ["ctrl-space", "ctrl-shift-space"] {
            for allow in [None, Some(false), Some(true)] {
                assert_eq!(status(binding, allow), (false, "Hyprland global shortcut is not verified. Use the tray or window controls."));
            }
        }
        for allow in [None, Some(false), Some(true)] {
            assert_eq!(status("off", allow), (false, "Global shortcut disabled."));
        }
        assert!(!status("ctrl-shift-space", Some(true)).0);
        assert!(!status("off", None).0);
        assert!(!status("ctrl-space", Some(true)).0);
    }
}
