use serde::{Deserialize, Serialize};

use super::provider::GamepadError;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GamepadButtons {
    #[serde(rename = "A", default)]
    pub a: bool,
    #[serde(rename = "B", default)]
    pub b: bool,
    #[serde(rename = "X", default)]
    pub x: bool,
    #[serde(rename = "Y", default)]
    pub y: bool,
    #[serde(rename = "LB", default)]
    pub lb: bool,
    #[serde(rename = "RB", default)]
    pub rb: bool,
    #[serde(rename = "Start", default)]
    pub start: bool,
    #[serde(rename = "Select", default)]
    pub select: bool,
    #[serde(rename = "L3", default)]
    pub l3: bool,
    #[serde(rename = "R3", default)]
    pub r3: bool,
    #[serde(default)]
    pub up: bool,
    #[serde(default)]
    pub down: bool,
    #[serde(default)]
    pub left: bool,
    #[serde(default)]
    pub right: bool,
}

impl GamepadButtons {
    pub fn any_pressed(&self) -> bool {
        self.a
            || self.b
            || self.x
            || self.y
            || self.lb
            || self.rb
            || self.start
            || self.select
            || self.l3
            || self.r3
            || self.up
            || self.down
            || self.left
            || self.right
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GamepadAxes {
    #[serde(default)]
    pub left_x: f32,
    #[serde(default)]
    pub left_y: f32,
    #[serde(default)]
    pub right_x: f32,
    #[serde(default)]
    pub right_y: f32,
}

impl GamepadAxes {
    pub fn is_neutral(&self) -> bool {
        self.left_x == 0.0 && self.left_y == 0.0 && self.right_x == 0.0 && self.right_y == 0.0
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct GamepadTriggers {
    #[serde(default)]
    pub left: f32,
    #[serde(default)]
    pub right: f32,
}

impl GamepadTriggers {
    pub fn is_neutral(&self) -> bool {
        self.left == 0.0 && self.right == 0.0
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct GamepadState {
    pub sequence: u64,
    #[serde(default)]
    pub buttons: GamepadButtons,
    #[serde(default)]
    pub axes: GamepadAxes,
    #[serde(default)]
    pub triggers: GamepadTriggers,
}

impl GamepadState {
    pub fn neutral(sequence: u64) -> Self {
        Self {
            sequence,
            ..Self::default()
        }
    }

    pub fn is_neutral(&self) -> bool {
        !self.buttons.any_pressed() && self.axes.is_neutral() && self.triggers.is_neutral()
    }

    /// Rejects non-finite floats (`NaN`, `Infinity`) and clamps axes to `[-1, 1]`
    /// and triggers to `[0, 1]`.
    pub fn validate_and_clamp(&self) -> Result<Self, GamepadError> {
        let axis_values = [
            ("axes.leftX", self.axes.left_x),
            ("axes.leftY", self.axes.left_y),
            ("axes.rightX", self.axes.right_x),
            ("axes.rightY", self.axes.right_y),
        ];
        for (name, value) in axis_values {
            if !value.is_finite() {
                return Err(GamepadError::InvalidInput(format!(
                    "{name} must be a finite number"
                )));
            }
        }

        let trigger_values = [
            ("triggers.left", self.triggers.left),
            ("triggers.right", self.triggers.right),
        ];
        for (name, value) in trigger_values {
            if !value.is_finite() {
                return Err(GamepadError::InvalidInput(format!(
                    "{name} must be a finite number"
                )));
            }
        }

        Ok(Self {
            sequence: self.sequence,
            buttons: self.buttons,
            axes: GamepadAxes {
                left_x: self.axes.left_x.clamp(-1.0, 1.0),
                left_y: self.axes.left_y.clamp(-1.0, 1.0),
                right_x: self.axes.right_x.clamp(-1.0, 1.0),
                right_y: self.axes.right_y.clamp(-1.0, 1.0),
            },
            triggers: GamepadTriggers {
                left: self.triggers.left.clamp(0.0, 1.0),
                right: self.triggers.right.clamp(0.0, 1.0),
            },
        })
    }
}

/// Converts a normalized axis value (`-1.0..=1.0`, up = positive) to XInput `i16`.
pub fn axis_to_i16(value: f32) -> i16 {
    let clamped = value.clamp(-1.0, 1.0);
    if clamped >= 0.0 {
        (clamped * i16::MAX as f32).round() as i16
    } else {
        (clamped * 32768.0).round().clamp(i16::MIN as f32, 0.0) as i16
    }
}

/// Converts a normalized trigger value (`0.0..=1.0`) to XInput `u8`.
pub fn trigger_to_u8(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * u8::MAX as f32).round() as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn axis_and_trigger_conversion_bounds() {
        assert_eq!(axis_to_i16(0.0), 0);
        assert_eq!(axis_to_i16(1.0), i16::MAX);
        assert_eq!(axis_to_i16(-1.0), i16::MIN);
        assert_eq!(axis_to_i16(2.5), i16::MAX);
        assert_eq!(axis_to_i16(-5.0), i16::MIN);

        assert_eq!(trigger_to_u8(0.0), 0);
        assert_eq!(trigger_to_u8(1.0), 255);
        assert_eq!(trigger_to_u8(-1.0), 0);
        assert_eq!(trigger_to_u8(1.5), 255);
    }

    #[test]
    fn validate_rejects_nan_and_infinity() {
        let mut state = GamepadState::neutral(1);
        state.axes.left_x = f32::NAN;
        assert!(matches!(
            state.validate_and_clamp(),
            Err(GamepadError::InvalidInput(_))
        ));

        let mut state_inf = GamepadState::neutral(2);
        state_inf.triggers.right = f32::INFINITY;
        assert!(matches!(
            state_inf.validate_and_clamp(),
            Err(GamepadError::InvalidInput(_))
        ));
    }

    #[test]
    fn validate_clamps_ranges() {
        let state = GamepadState {
            sequence: 5,
            buttons: GamepadButtons {
                a: true,
                ..Default::default()
            },
            axes: GamepadAxes {
                left_x: 1.8,
                left_y: -2.0,
                right_x: 0.5,
                right_y: -0.25,
            },
            triggers: GamepadTriggers {
                left: -0.4,
                right: 1.7,
            },
        };

        let sanitized = state.validate_and_clamp().expect("valid state");
        assert_eq!(sanitized.axes.left_x, 1.0);
        assert_eq!(sanitized.axes.left_y, -1.0);
        assert_eq!(sanitized.triggers.left, 0.0);
        assert_eq!(sanitized.triggers.right, 1.0);
        assert!(!sanitized.is_neutral());
    }
}
