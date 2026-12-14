use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Rotation {
    #[default]
    Normal,
    Left,
    Inverted,
    Right,
}

impl Rotation {
    pub fn from_randr(bits: u16) -> Result<Self, String> {
        match bits {
            1 => Ok(Self::Normal),
            2 => Ok(Self::Left),
            4 => Ok(Self::Inverted),
            8 => Ok(Self::Right),
            _ => Err(format!("Unsupported RandR rotation/reflection: {bits:#x}")),
        }
    }

    pub fn dimensions(self, width: i32, height: i32) -> (i32, i32) {
        match self {
            Self::Left | Self::Right => (height, width),
            _ => (width, height),
        }
    }
}

impl fmt::Display for Rotation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Normal => "normal",
            Self::Left => "left",
            Self::Inverted => "inverted",
            Self::Right => "right",
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction { Left, Right, Up, Down }

impl Direction {
    pub fn parse(value: &str) -> Result<Self, String> {
        match value {
            "left" => Ok(Self::Left),
            "right" => Ok(Self::Right),
            "up" | "top" => Ok(Self::Up),
            "down" | "bottom" => Ok(Self::Down),
            _ => Err(format!("Invalid direction: {value}")),
        }
    }
    pub fn delta(self) -> (i32, i32) {
        match self {
            Self::Left => (-1, 0), Self::Right => (1, 0),
            Self::Up => (0, -1), Self::Down => (0, 1),
        }
    }
    pub fn opposite(self) -> Self {
        match self {
            Self::Left => Self::Right, Self::Right => Self::Left,
            Self::Up => Self::Down, Self::Down => Self::Up,
        }
    }
    pub fn horizontal(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Alignment {
    #[default]
    Start,
    Center,
    End,
}

impl Alignment {
    pub fn parse(edge: &str, direction: Direction) -> Result<Self, String> {
        match (edge, direction.horizontal()) {
            ("center", _) => Ok(Self::Center),
            ("top", true) | ("left", false) => Ok(Self::Start),
            ("bottom", true) | ("right", false) => Ok(Self::End),
            _ => Err(format!("Invalid alignment {edge} for {direction:?}")),
        }
    }
    pub fn offset(self, reference: i32, subject: i32) -> i32 {
        match self {
            Self::Start => 0,
            Self::Center => (reference - subject) / 2,
            Self::End => reference - subject,
        }
    }
    pub fn infer(offset: i32, reference: i32, subject: i32) -> Self {
        if offset == 0 { Self::Start }
        else if offset == (reference - subject) / 2 { Self::Center }
        else if offset == reference - subject { Self::End }
        else { Self::Start }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32, pub y: i32, pub width: i32, pub height: i32,
}
impl Rect {
    pub fn right(self) -> i32 { self.x + self.width }
    pub fn bottom(self) -> i32 { self.y + self.height }
    pub fn overlaps(self, other: Self) -> bool {
        self.x < other.right() && other.x < self.right()
            && self.y < other.bottom() && other.y < self.bottom()
    }
    pub fn adjacency(self, other: Self) -> Option<Direction> {
        let vertical_overlap = self.y < other.bottom() && other.y < self.bottom();
        let horizontal_overlap = self.x < other.right() && other.x < self.right();
        if vertical_overlap && self.right() == other.x { Some(Direction::Right) }
        else if vertical_overlap && other.right() == self.x { Some(Direction::Left) }
        else if horizontal_overlap && self.bottom() == other.y { Some(Direction::Down) }
        else if horizontal_overlap && other.bottom() == self.y { Some(Direction::Up) }
        else { None }
    }
}

#[derive(Clone, Debug)]
pub struct Output {
    pub name: String,
    pub identity: Option<String>,
    pub monitor_model: Option<String>,
    pub connected: bool,
    pub primary: bool,
    pub preferred: Option<(i32, i32)>,
    pub rect: Option<Rect>,
    pub rotation: Rotation,
    pub native_active: bool,
}
