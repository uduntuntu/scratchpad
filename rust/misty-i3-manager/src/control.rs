#[derive(Default)]
pub struct Control {
    debug_enabled: bool,
}

impl Control {
    pub fn debug_enabled(&self) -> bool {
        self.debug_enabled
    }

    pub fn handle_tick(&mut self, payload: &str) -> Option<bool> {
        let enabled = match payload {
            "misty-i3-manager:debug:on" => true,
            "misty-i3-manager:debug:off" => false,
            _ => return None,
        };

        if self.debug_enabled == enabled {
            return None;
        }

        self.debug_enabled = enabled;
        Some(enabled)
    }
}
