// Generated from bridge/protocol.schema by `cargo xtask protocol`. Do not edit.
#![allow(clippy::clone_on_copy)]

use crate::memory_handle::OwnedFd;
use crate::wire::{DecodeError, Reader, Wire};
use solene_core::{
    AuthId, ClipboardReadId, DownloadPathId, FilePickerId, FrameId, PermissionId, RequestId, ViewId,
};

/// Changes with the schema. The bridge refuses to start when its hash differs.
pub const PROTOCOL_HASH: u64 = 0x6cb61905e63fb8c5;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewportSize {
    pub width: u32,
    pub height: u32,
    pub scale: f32,
}

impl Wire for ViewportSize {
    const MIN_SIZE: usize =
        <u32 as Wire>::MIN_SIZE + <u32 as Wire>::MIN_SIZE + <f32 as Wire>::MIN_SIZE;

    fn encode(&self, out: &mut Vec<u8>) {
        self.width.encode(out);
        self.height.encode(out);
        self.scale.encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let width = Wire::decode(reader)?;
        let height = Wire::decode(reader)?;
        let scale = Wire::decode(reader)?;
        Ok(Self {
            width,
            height,
            scale,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PixelFormat {
    Bgra8888Premultiplied,
    Rgba8888Premultiplied,
    /// Opaque BGRX8888; the unused X byte is ignored.
    Bgrx8888,
    /// Opaque RGBX8888; the unused X byte is ignored.
    Rgbx8888,
}

impl Wire for PixelFormat {
    const MIN_SIZE: usize = 1;

    fn encode(&self, out: &mut Vec<u8>) {
        (*self as u8).encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(match u8::decode(reader)? {
            0 => Self::Bgra8888Premultiplied,
            1 => Self::Rgba8888Premultiplied,
            2 => Self::Bgrx8888,
            3 => Self::Rgbx8888,
            tag => {
                return Err(DecodeError::UnknownTag {
                    what: "PixelFormat",
                    tag: tag.into(),
                });
            }
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CpuFrame {
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    pub format: PixelFormat,
    pub pixels: Vec<u8>,
}

impl Wire for CpuFrame {
    const MIN_SIZE: usize = <u32 as Wire>::MIN_SIZE
        + <u32 as Wire>::MIN_SIZE
        + <u32 as Wire>::MIN_SIZE
        + <PixelFormat as Wire>::MIN_SIZE;

    fn encode(&self, out: &mut Vec<u8>) {
        self.width.encode(out);
        self.height.encode(out);
        self.stride.encode(out);
        self.format.encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let width = Wire::decode(reader)?;
        let height = Wire::decode(reader)?;
        let stride = Wire::decode(reader)?;
        let format = Wire::decode(reader)?;
        let pixels = Vec::new();
        Ok(Self {
            width,
            height,
            stride,
            format,
            pixels,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DmaBufPlane {
    pub object_index: u32,
    pub offset: u32,
    pub pitch: u32,
}

impl Wire for DmaBufPlane {
    const MIN_SIZE: usize =
        <u32 as Wire>::MIN_SIZE + <u32 as Wire>::MIN_SIZE + <u32 as Wire>::MIN_SIZE;

    fn encode(&self, out: &mut Vec<u8>) {
        self.object_index.encode(out);
        self.offset.encode(out);
        self.pitch.encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let object_index = Wire::decode(reader)?;
        let offset = Wire::decode(reader)?;
        let pitch = Wire::decode(reader)?;
        Ok(Self {
            object_index,
            offset,
            pitch,
        })
    }
}

#[derive(Debug)]
pub struct DmaBufFrame {
    /// Full allocated buffer width (matches plane pitches and DRM modifier).
    pub width: u32,
    /// Full allocated buffer height (matches plane pitches and DRM modifier).
    pub height: u32,
    /// Painted viewport width inside `0..=width` for clean-aperture cropping.
    pub painted_width: u32,
    /// Painted viewport height inside `0..=height` for clean-aperture cropping.
    pub painted_height: u32,
    pub drm_format: u32,
    pub modifier: u64,
    pub objects: Vec<OwnedFd>,
    pub planes: Vec<DmaBufPlane>,
}

impl Wire for DmaBufFrame {
    const MIN_SIZE: usize = <u32 as Wire>::MIN_SIZE
        + <u32 as Wire>::MIN_SIZE
        + <u32 as Wire>::MIN_SIZE
        + <u32 as Wire>::MIN_SIZE
        + <u32 as Wire>::MIN_SIZE
        + <u64 as Wire>::MIN_SIZE
        + <Vec<DmaBufPlane> as Wire>::MIN_SIZE;

    fn encode(&self, out: &mut Vec<u8>) {
        self.width.encode(out);
        self.height.encode(out);
        self.painted_width.encode(out);
        self.painted_height.encode(out);
        self.drm_format.encode(out);
        self.modifier.encode(out);
        self.planes.encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let width = Wire::decode(reader)?;
        let height = Wire::decode(reader)?;
        let painted_width = Wire::decode(reader)?;
        let painted_height = Wire::decode(reader)?;
        let drm_format = Wire::decode(reader)?;
        let modifier = Wire::decode(reader)?;
        let objects = Vec::new();
        let planes = Wire::decode(reader)?;
        Ok(Self {
            width,
            height,
            painted_width,
            painted_height,
            drm_format,
            modifier,
            objects,
            planes,
        })
    }
}

#[derive(Debug)]
pub enum FrameData {
    Cpu(CpuFrame),
    DmaBuf(DmaBufFrame),
}

impl Wire for FrameData {
    const MIN_SIZE: usize = 1;

    fn encode(&self, out: &mut Vec<u8>) {
        match self {
            Self::Cpu(value) => {
                0u8.encode(out);
                value.encode(out);
            }
            Self::DmaBuf(value) => {
                1u8.encode(out);
                value.encode(out);
            }
        }
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(match u8::decode(reader)? {
            0 => Self::Cpu(Wire::decode(reader)?),
            1 => Self::DmaBuf(Wire::decode(reader)?),
            tag => {
                return Err(DecodeError::UnknownTag {
                    what: "FrameData",
                    tag: tag.into(),
                });
            }
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineError {
    NotRunning,
    Closed,
    InvalidView(ViewId),
    InvalidRequest(RequestId),
    Unsupported(String),
    Backend(String),
}

impl Wire for EngineError {
    const MIN_SIZE: usize = 1;

    fn encode(&self, out: &mut Vec<u8>) {
        match self {
            Self::NotRunning => 0u8.encode(out),
            Self::Closed => 1u8.encode(out),
            Self::InvalidView(value) => {
                2u8.encode(out);
                value.encode(out);
            }
            Self::InvalidRequest(value) => {
                3u8.encode(out);
                value.encode(out);
            }
            Self::Unsupported(value) => {
                4u8.encode(out);
                value.encode(out);
            }
            Self::Backend(value) => {
                5u8.encode(out);
                value.encode(out);
            }
        }
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(match u8::decode(reader)? {
            0 => Self::NotRunning,
            1 => Self::Closed,
            2 => Self::InvalidView(Wire::decode(reader)?),
            3 => Self::InvalidRequest(Wire::decode(reader)?),
            4 => Self::Unsupported(Wire::decode(reader)?),
            5 => Self::Backend(Wire::decode(reader)?),
            tag => {
                return Err(DecodeError::UnknownTag {
                    what: "EngineError",
                    tag: tag.into(),
                });
            }
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct KeyModifiers {
    pub alt: bool,
    pub ctrl: bool,
    pub shift: bool,
    pub super_key: bool,
    pub keypad: bool,
}

impl KeyModifiers {
    pub const fn bits(self) -> u32 {
        self.alt as u32
            | (self.ctrl as u32) << 1
            | (self.shift as u32) << 2
            | (self.super_key as u32) << 3
            | (self.keypad as u32) << 4
    }

    /// `None` when a bit outside the known flags is set.
    pub const fn from_bits(bits: u32) -> Option<Self> {
        if bits >> 5 != 0 {
            return None;
        }
        Some(Self {
            alt: bits & 1 != 0,
            ctrl: bits & 2 != 0,
            shift: bits & 4 != 0,
            super_key: bits & 8 != 0,
            keypad: bits & 16 != 0,
        })
    }
}

impl Wire for KeyModifiers {
    const MIN_SIZE: usize = 1;

    fn encode(&self, out: &mut Vec<u8>) {
        (self.bits() as u8).encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let bits = u32::from(u8::decode(reader)?);
        Self::from_bits(bits).ok_or(DecodeError::UnknownTag {
            what: "KeyModifiers",
            tag: bits,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseEventType {
    Move,
    Down,
    Up,
    Leave,
    Cancel,
    Wheel,
}

impl Wire for MouseEventType {
    const MIN_SIZE: usize = 1;

    fn encode(&self, out: &mut Vec<u8>) {
        (*self as u8).encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(match u8::decode(reader)? {
            0 => Self::Move,
            1 => Self::Down,
            2 => Self::Up,
            3 => Self::Leave,
            4 => Self::Cancel,
            5 => Self::Wheel,
            tag => {
                return Err(DecodeError::UnknownTag {
                    what: "MouseEventType",
                    tag: tag.into(),
                });
            }
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MouseButton {
    #[default]
    None,
    Primary,
    Middle,
    Secondary,
    Backward,
    Forward,
}

impl Wire for MouseButton {
    const MIN_SIZE: usize = 1;

    fn encode(&self, out: &mut Vec<u8>) {
        (*self as u8).encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(match u8::decode(reader)? {
            0 => Self::None,
            1 => Self::Primary,
            2 => Self::Middle,
            3 => Self::Secondary,
            4 => Self::Backward,
            5 => Self::Forward,
            tag => {
                return Err(DecodeError::UnknownTag {
                    what: "MouseButton",
                    tag: tag.into(),
                });
            }
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MouseButtons {
    pub primary: bool,
    pub middle: bool,
    pub secondary: bool,
    pub backward: bool,
    pub forward: bool,
}

impl MouseButtons {
    pub const fn bits(self) -> u32 {
        self.primary as u32
            | (self.middle as u32) << 1
            | (self.secondary as u32) << 2
            | (self.backward as u32) << 3
            | (self.forward as u32) << 4
    }

    /// `None` when a bit outside the known flags is set.
    pub const fn from_bits(bits: u32) -> Option<Self> {
        if bits >> 5 != 0 {
            return None;
        }
        Some(Self {
            primary: bits & 1 != 0,
            middle: bits & 2 != 0,
            secondary: bits & 4 != 0,
            backward: bits & 8 != 0,
            forward: bits & 16 != 0,
        })
    }
}

impl Wire for MouseButtons {
    const MIN_SIZE: usize = 1;

    fn encode(&self, out: &mut Vec<u8>) {
        (self.bits() as u8).encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let bits = u32::from(u8::decode(reader)?);
        Self::from_bits(bits).ok_or(DecodeError::UnknownTag {
            what: "MouseButtons",
            tag: bits,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WheelPrecision {
    Discrete,
    Precise,
}

impl Wire for WheelPrecision {
    const MIN_SIZE: usize = 1;

    fn encode(&self, out: &mut Vec<u8>) {
        (*self as u8).encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(match u8::decode(reader)? {
            0 => Self::Discrete,
            1 => Self::Precise,
            tag => {
                return Err(DecodeError::UnknownTag {
                    what: "WheelPrecision",
                    tag: tag.into(),
                });
            }
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollGesturePhase {
    None,
    Ongoing,
    Momentum,
    Ended,
}

impl Wire for ScrollGesturePhase {
    const MIN_SIZE: usize = 1;

    fn encode(&self, out: &mut Vec<u8>) {
        (*self as u8).encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(match u8::decode(reader)? {
            0 => Self::None,
            1 => Self::Ongoing,
            2 => Self::Momentum,
            3 => Self::Ended,
            tag => {
                return Err(DecodeError::UnknownTag {
                    what: "ScrollGesturePhase",
                    tag: tag.into(),
                });
            }
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerType {
    Mouse,
    Pen,
    Touch,
}

impl Wire for PointerType {
    const MIN_SIZE: usize = 1;

    fn encode(&self, out: &mut Vec<u8>) {
        (*self as u8).encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(match u8::decode(reader)? {
            0 => Self::Mouse,
            1 => Self::Pen,
            2 => Self::Touch,
            tag => {
                return Err(DecodeError::UnknownTag {
                    what: "PointerType",
                    tag: tag.into(),
                });
            }
        })
    }
}

/// Mouse input in logical CSS pixels relative to the page viewport.
#[derive(Debug, Clone, PartialEq)]
pub struct MouseInput {
    pub event_type: MouseEventType,
    pub x: f32,
    pub y: f32,
    pub button: MouseButton,
    pub buttons: MouseButtons,
    pub modifiers: KeyModifiers,
    pub click_count: i32,
    pub wheel_delta_x: f32,
    pub wheel_delta_y: f32,
    pub wheel_precision: WheelPrecision,
    pub scroll_phase: ScrollGesturePhase,
    pub pointer_type: PointerType,
}

impl Wire for MouseInput {
    const MIN_SIZE: usize = <MouseEventType as Wire>::MIN_SIZE
        + <f32 as Wire>::MIN_SIZE
        + <f32 as Wire>::MIN_SIZE
        + <MouseButton as Wire>::MIN_SIZE
        + <MouseButtons as Wire>::MIN_SIZE
        + <KeyModifiers as Wire>::MIN_SIZE
        + <i32 as Wire>::MIN_SIZE
        + <f32 as Wire>::MIN_SIZE
        + <f32 as Wire>::MIN_SIZE
        + <WheelPrecision as Wire>::MIN_SIZE
        + <ScrollGesturePhase as Wire>::MIN_SIZE
        + <PointerType as Wire>::MIN_SIZE;

    fn encode(&self, out: &mut Vec<u8>) {
        self.event_type.encode(out);
        self.x.encode(out);
        self.y.encode(out);
        self.button.encode(out);
        self.buttons.encode(out);
        self.modifiers.encode(out);
        self.click_count.encode(out);
        self.wheel_delta_x.encode(out);
        self.wheel_delta_y.encode(out);
        self.wheel_precision.encode(out);
        self.scroll_phase.encode(out);
        self.pointer_type.encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let event_type = Wire::decode(reader)?;
        let x = Wire::decode(reader)?;
        let y = Wire::decode(reader)?;
        let button = Wire::decode(reader)?;
        let buttons = Wire::decode(reader)?;
        let modifiers = Wire::decode(reader)?;
        let click_count = Wire::decode(reader)?;
        let wheel_delta_x = Wire::decode(reader)?;
        let wheel_delta_y = Wire::decode(reader)?;
        let wheel_precision = Wire::decode(reader)?;
        let scroll_phase = Wire::decode(reader)?;
        let pointer_type = Wire::decode(reader)?;
        Ok(Self {
            event_type,
            x,
            y,
            button,
            buttons,
            modifiers,
            click_count,
            wheel_delta_x,
            wheel_delta_y,
            wheel_precision,
            scroll_phase,
            pointer_type,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyEventType {
    Down,
    Up,
}

impl Wire for KeyEventType {
    const MIN_SIZE: usize = 1;

    fn encode(&self, out: &mut Vec<u8>) {
        (*self as u8).encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(match u8::decode(reader)? {
            0 => Self::Down,
            1 => Self::Up,
            tag => {
                return Err(DecodeError::UnknownTag {
                    what: "KeyEventType",
                    tag: tag.into(),
                });
            }
        })
    }
}

/// Keyboard input. `key_code`, `physical_key` and `unmodified_key` are
/// Ladybird `Web::UIEvents::KeyCode` numeric values (0 = invalid).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyInput {
    pub event_type: KeyEventType,
    pub modifiers: KeyModifiers,
    pub key_code: u32,
    pub physical_key: u32,
    pub unmodified_key: u32,
    pub code_point: u32,
    pub repeat: bool,
    pub should_insert_text: bool,
}

impl Wire for KeyInput {
    const MIN_SIZE: usize = <KeyEventType as Wire>::MIN_SIZE
        + <KeyModifiers as Wire>::MIN_SIZE
        + <u32 as Wire>::MIN_SIZE
        + <u32 as Wire>::MIN_SIZE
        + <u32 as Wire>::MIN_SIZE
        + <u32 as Wire>::MIN_SIZE
        + <bool as Wire>::MIN_SIZE
        + <bool as Wire>::MIN_SIZE;

    fn encode(&self, out: &mut Vec<u8>) {
        self.event_type.encode(out);
        self.modifiers.encode(out);
        self.key_code.encode(out);
        self.physical_key.encode(out);
        self.unmodified_key.encode(out);
        self.code_point.encode(out);
        self.repeat.encode(out);
        self.should_insert_text.encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let event_type = Wire::decode(reader)?;
        let modifiers = Wire::decode(reader)?;
        let key_code = Wire::decode(reader)?;
        let physical_key = Wire::decode(reader)?;
        let unmodified_key = Wire::decode(reader)?;
        let code_point = Wire::decode(reader)?;
        let repeat = Wire::decode(reader)?;
        let should_insert_text = Wire::decode(reader)?;
        Ok(Self {
            event_type,
            modifiers,
            key_code,
            physical_key,
            unmodified_key,
            code_point,
            repeat,
            should_insert_text,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextInputEvent {
    SetMarked(String),
    Commit {
        text: String,
        replacement_start: i32,
        replacement_length: i32,
    },
    Unmark,
}

impl Wire for TextInputEvent {
    const MIN_SIZE: usize = 1;

    fn encode(&self, out: &mut Vec<u8>) {
        match self {
            Self::SetMarked(value) => {
                0u8.encode(out);
                value.encode(out);
            }
            Self::Commit {
                text,
                replacement_start,
                replacement_length,
            } => {
                1u8.encode(out);
                text.encode(out);
                replacement_start.encode(out);
                replacement_length.encode(out);
            }
            Self::Unmark => 2u8.encode(out),
        }
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(match u8::decode(reader)? {
            0 => Self::SetMarked(Wire::decode(reader)?),
            1 => {
                let text = Wire::decode(reader)?;
                let replacement_start = Wire::decode(reader)?;
                let replacement_length = Wire::decode(reader)?;
                Self::Commit {
                    text,
                    replacement_start,
                    replacement_length,
                }
            }
            2 => Self::Unmark,
            tag => {
                return Err(DecodeError::UnknownTag {
                    what: "TextInputEvent",
                    tag: tag.into(),
                });
            }
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorShape {
    None,
    Hidden,
    Arrow,
    Crosshair,
    IBeam,
    ResizeHorizontal,
    ResizeVertical,
    ResizeDiagonalTlbr,
    ResizeDiagonalBltr,
    ResizeColumn,
    ResizeRow,
    Hand,
    Help,
    OpenHand,
    Drag,
    DragCopy,
    DragLink,
    Move,
    Wait,
    Progress,
    Disallowed,
    Eyedropper,
    ZoomIn,
    ZoomOut,
}

impl Wire for CursorShape {
    const MIN_SIZE: usize = 1;

    fn encode(&self, out: &mut Vec<u8>) {
        (*self as u8).encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(match u8::decode(reader)? {
            0 => Self::None,
            1 => Self::Hidden,
            2 => Self::Arrow,
            3 => Self::Crosshair,
            4 => Self::IBeam,
            5 => Self::ResizeHorizontal,
            6 => Self::ResizeVertical,
            7 => Self::ResizeDiagonalTlbr,
            8 => Self::ResizeDiagonalBltr,
            9 => Self::ResizeColumn,
            10 => Self::ResizeRow,
            11 => Self::Hand,
            12 => Self::Help,
            13 => Self::OpenHand,
            14 => Self::Drag,
            15 => Self::DragCopy,
            16 => Self::DragLink,
            17 => Self::Move,
            18 => Self::Wait,
            19 => Self::Progress,
            20 => Self::Disallowed,
            21 => Self::Eyedropper,
            22 => Self::ZoomIn,
            23 => Self::ZoomOut,
            tag => {
                return Err(DecodeError::UnknownTag {
                    what: "CursorShape",
                    tag: tag.into(),
                });
            }
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputMode {
    None,
    Text,
    Telephone,
    Url,
    Email,
    Numeric,
    Decimal,
    Search,
}

impl Wire for InputMode {
    const MIN_SIZE: usize = 1;

    fn encode(&self, out: &mut Vec<u8>) {
        (*self as u8).encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(match u8::decode(reader)? {
            0 => Self::None,
            1 => Self::Text,
            2 => Self::Telephone,
            3 => Self::Url,
            4 => Self::Email,
            5 => Self::Numeric,
            6 => Self::Decimal,
            7 => Self::Search,
            tag => {
                return Err(DecodeError::UnknownTag {
                    what: "InputMode",
                    tag: tag.into(),
                });
            }
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct InputMethodState {
    pub enabled: bool,
    pub sensitive: bool,
    pub cursor_position: i32,
    pub anchor_position: i32,
    /// Logical-pixel caret rectangle relative to the page viewport.
    pub caret_rect: Option<(f32, f32, f32, f32)>,
    pub input_mode: InputMode,
}

impl Wire for InputMethodState {
    const MIN_SIZE: usize = <bool as Wire>::MIN_SIZE
        + <bool as Wire>::MIN_SIZE
        + <i32 as Wire>::MIN_SIZE
        + <i32 as Wire>::MIN_SIZE
        + <Option<(f32, f32, f32, f32)> as Wire>::MIN_SIZE
        + <InputMode as Wire>::MIN_SIZE
        + <String as Wire>::MIN_SIZE
        + <String as Wire>::MIN_SIZE;

    fn encode(&self, out: &mut Vec<u8>) {
        self.enabled.encode(out);
        self.sensitive.encode(out);
        self.cursor_position.encode(out);
        self.anchor_position.encode(out);
        self.caret_rect.encode(out);
        self.input_mode.encode(out);
        <String as Default>::default().encode(out);
        <String as Default>::default().encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let enabled = Wire::decode(reader)?;
        let sensitive = Wire::decode(reader)?;
        let cursor_position = Wire::decode(reader)?;
        let anchor_position = Wire::decode(reader)?;
        let caret_rect = Wire::decode(reader)?;
        let input_mode = Wire::decode(reader)?;
        <String as Wire>::skip(reader)?;
        <String as Wire>::skip(reader)?;
        Ok(Self {
            enabled,
            sensitive,
            cursor_position,
            anchor_position,
            caret_rect,
            input_mode,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogKind {
    Alert,
    Confirm,
    Prompt,
    /// Leave a page that may have unsaved changes.
    BeforeUnload,
}

impl Wire for DialogKind {
    const MIN_SIZE: usize = 1;

    fn encode(&self, out: &mut Vec<u8>) {
        (*self as u8).encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(match u8::decode(reader)? {
            0 => Self::Alert,
            1 => Self::Confirm,
            2 => Self::Prompt,
            3 => Self::BeforeUnload,
            tag => {
                return Err(DecodeError::UnknownTag {
                    what: "DialogKind",
                    tag: tag.into(),
                });
            }
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextMenuKind {
    Page,
    Link,
    Image,
    Media,
}

impl Wire for ContextMenuKind {
    const MIN_SIZE: usize = 1;

    fn encode(&self, out: &mut Vec<u8>) {
        (*self as u8).encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(match u8::decode(reader)? {
            0 => Self::Page,
            1 => Self::Link,
            2 => Self::Image,
            3 => Self::Media,
            tag => {
                return Err(DecodeError::UnknownTag {
                    what: "ContextMenuKind",
                    tag: tag.into(),
                });
            }
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContextMenuRequested {
    pub view_id: ViewId,
    pub kind: ContextMenuKind,
    pub x: i32,
    pub y: i32,
    pub is_editable: bool,
    pub link_url: Option<String>,
    pub page_url: Option<String>,
    pub selected_text: Option<String>,
    pub image_can_be_copied: bool,
    pub has_media: bool,
    pub extension_menus_json: Option<String>,
}

impl Wire for ContextMenuRequested {
    const MIN_SIZE: usize = <ViewId as Wire>::MIN_SIZE
        + <ContextMenuKind as Wire>::MIN_SIZE
        + <i32 as Wire>::MIN_SIZE
        + <i32 as Wire>::MIN_SIZE
        + <bool as Wire>::MIN_SIZE
        + <Option<String> as Wire>::MIN_SIZE
        + <Option<String> as Wire>::MIN_SIZE
        + <Option<String> as Wire>::MIN_SIZE
        + <bool as Wire>::MIN_SIZE
        + <bool as Wire>::MIN_SIZE
        + <Option<String> as Wire>::MIN_SIZE;

    fn encode(&self, out: &mut Vec<u8>) {
        self.view_id.encode(out);
        self.kind.encode(out);
        self.x.encode(out);
        self.y.encode(out);
        self.is_editable.encode(out);
        self.link_url.encode(out);
        self.page_url.encode(out);
        self.selected_text.encode(out);
        self.image_can_be_copied.encode(out);
        self.has_media.encode(out);
        self.extension_menus_json.encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let view_id = Wire::decode(reader)?;
        let kind = Wire::decode(reader)?;
        let x = Wire::decode(reader)?;
        let y = Wire::decode(reader)?;
        let is_editable = Wire::decode(reader)?;
        let link_url = Wire::decode(reader)?;
        let page_url = Wire::decode(reader)?;
        let selected_text = Wire::decode(reader)?;
        let image_can_be_copied = Wire::decode(reader)?;
        let has_media = Wire::decode(reader)?;
        let extension_menus_json = Wire::decode(reader)?;
        Ok(Self {
            view_id,
            kind,
            x,
            y,
            is_editable,
            link_url,
            page_url,
            selected_text,
            image_can_be_copied,
            has_media,
            extension_menus_json,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextMenuAction {
    CopyImage,
    MediaTogglePlay,
    MediaToggleMute,
    MediaToggleControls,
    MediaToggleLoop,
    MediaToggleStatistics,
    MediaTogglePictureInPicture,
    MediaToggleFullscreen,
    SelectAll,
}

impl Wire for ContextMenuAction {
    const MIN_SIZE: usize = 1;

    fn encode(&self, out: &mut Vec<u8>) {
        (*self as u8).encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(match u8::decode(reader)? {
            0 => Self::CopyImage,
            1 => Self::MediaTogglePlay,
            2 => Self::MediaToggleMute,
            3 => Self::MediaToggleControls,
            4 => Self::MediaToggleLoop,
            5 => Self::MediaToggleStatistics,
            6 => Self::MediaTogglePictureInPicture,
            7 => Self::MediaToggleFullscreen,
            8 => Self::SelectAll,
            tag => {
                return Err(DecodeError::UnknownTag {
                    what: "ContextMenuAction",
                    tag: tag.into(),
                });
            }
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionKind {
    Camera,
    Geolocation,
    Microphone,
    Notifications,
}

impl Wire for PermissionKind {
    const MIN_SIZE: usize = 1;

    fn encode(&self, out: &mut Vec<u8>) {
        (*self as u8).encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(match u8::decode(reader)? {
            0 => Self::Camera,
            1 => Self::Geolocation,
            2 => Self::Microphone,
            3 => Self::Notifications,
            tag => {
                return Err(DecodeError::UnknownTag {
                    what: "PermissionKind",
                    tag: tag.into(),
                });
            }
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionPromptKind {
    Question,
    SystemDeniedNotice,
}

impl Wire for PermissionPromptKind {
    const MIN_SIZE: usize = 1;

    fn encode(&self, out: &mut Vec<u8>) {
        (*self as u8).encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(match u8::decode(reader)? {
            0 => Self::Question,
            1 => Self::SystemDeniedNotice,
            tag => {
                return Err(DecodeError::UnknownTag {
                    what: "PermissionPromptKind",
                    tag: tag.into(),
                });
            }
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionOutcome {
    AllowAlways,
    AllowOnce,
    Block,
    Dismissed,
    Ignored,
    Canceled,
}

impl Wire for PermissionOutcome {
    const MIN_SIZE: usize = 1;

    fn encode(&self, out: &mut Vec<u8>) {
        (*self as u8).encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(match u8::decode(reader)? {
            0 => Self::AllowAlways,
            1 => Self::AllowOnce,
            2 => Self::Block,
            3 => Self::Dismissed,
            4 => Self::Ignored,
            5 => Self::Canceled,
            tag => {
                return Err(DecodeError::UnknownTag {
                    what: "PermissionOutcome",
                    tag: tag.into(),
                });
            }
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionRequest {
    pub permission_id: PermissionId,
    pub view_id: ViewId,
    pub permission: PermissionKind,
    pub kind: PermissionPromptKind,
    pub is_file: bool,
    pub show_os_hint: bool,
    pub origin: String,
}

impl Wire for PermissionRequest {
    const MIN_SIZE: usize = <PermissionId as Wire>::MIN_SIZE
        + <ViewId as Wire>::MIN_SIZE
        + <PermissionKind as Wire>::MIN_SIZE
        + <PermissionPromptKind as Wire>::MIN_SIZE
        + <bool as Wire>::MIN_SIZE
        + <bool as Wire>::MIN_SIZE
        + <String as Wire>::MIN_SIZE;

    fn encode(&self, out: &mut Vec<u8>) {
        self.permission_id.encode(out);
        self.view_id.encode(out);
        self.permission.encode(out);
        self.kind.encode(out);
        self.is_file.encode(out);
        self.show_os_hint.encode(out);
        self.origin.encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let permission_id = Wire::decode(reader)?;
        let view_id = Wire::decode(reader)?;
        let permission = Wire::decode(reader)?;
        let kind = Wire::decode(reader)?;
        let is_file = Wire::decode(reader)?;
        let show_os_hint = Wire::decode(reader)?;
        let origin = Wire::decode(reader)?;
        Ok(Self {
            permission_id,
            view_id,
            permission,
            kind,
            is_file,
            show_os_hint,
            origin,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthenticationRequest {
    pub auth_id: AuthId,
    pub view_id: ViewId,
    pub url: String,
    pub navigates_top_level: bool,
}

impl Wire for AuthenticationRequest {
    const MIN_SIZE: usize = <AuthId as Wire>::MIN_SIZE
        + <ViewId as Wire>::MIN_SIZE
        + <String as Wire>::MIN_SIZE
        + <bool as Wire>::MIN_SIZE;

    fn encode(&self, out: &mut Vec<u8>) {
        self.auth_id.encode(out);
        self.view_id.encode(out);
        self.url.encode(out);
        self.navigates_top_level.encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let auth_id = Wire::decode(reader)?;
        let view_id = Wire::decode(reader)?;
        let url = Wire::decode(reader)?;
        let navigates_top_level = Wire::decode(reader)?;
        Ok(Self {
            auth_id,
            view_id,
            url,
            navigates_top_level,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilePickerRequest {
    pub picker_id: FilePickerId,
    pub view_id: ViewId,
    pub allow_multiple: bool,
    pub accepted_types: String,
}

impl Wire for FilePickerRequest {
    const MIN_SIZE: usize = <FilePickerId as Wire>::MIN_SIZE
        + <ViewId as Wire>::MIN_SIZE
        + <bool as Wire>::MIN_SIZE
        + <String as Wire>::MIN_SIZE;

    fn encode(&self, out: &mut Vec<u8>) {
        self.picker_id.encode(out);
        self.view_id.encode(out);
        self.allow_multiple.encode(out);
        self.accepted_types.encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let picker_id = Wire::decode(reader)?;
        let view_id = Wire::decode(reader)?;
        let allow_multiple = Wire::decode(reader)?;
        let accepted_types = Wire::decode(reader)?;
        Ok(Self {
            picker_id,
            view_id,
            allow_multiple,
            accepted_types,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadStatus {
    InProgress,
    Paused,
    Completed,
    Canceled,
    Failed,
}

impl Wire for DownloadStatus {
    const MIN_SIZE: usize = 1;

    fn encode(&self, out: &mut Vec<u8>) {
        (*self as u8).encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(match u8::decode(reader)? {
            0 => Self::InProgress,
            1 => Self::Paused,
            2 => Self::Completed,
            3 => Self::Canceled,
            4 => Self::Failed,
            tag => {
                return Err(DecodeError::UnknownTag {
                    what: "DownloadStatus",
                    tag: tag.into(),
                });
            }
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadChange {
    Added,
    Updated,
    Removed,
}

impl Wire for DownloadChange {
    const MIN_SIZE: usize = 1;

    fn encode(&self, out: &mut Vec<u8>) {
        (*self as u8).encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(match u8::decode(reader)? {
            0 => Self::Added,
            1 => Self::Updated,
            2 => Self::Removed,
            tag => {
                return Err(DecodeError::UnknownTag {
                    what: "DownloadChange",
                    tag: tag.into(),
                });
            }
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadAction {
    Cancel,
    Pause,
    Resume,
    Retry,
    Remove,
}

impl Wire for DownloadAction {
    const MIN_SIZE: usize = 1;

    fn encode(&self, out: &mut Vec<u8>) {
        (*self as u8).encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(match u8::decode(reader)? {
            0 => Self::Cancel,
            1 => Self::Pause,
            2 => Self::Resume,
            3 => Self::Retry,
            4 => Self::Remove,
            tag => {
                return Err(DecodeError::UnknownTag {
                    what: "DownloadAction",
                    tag: tag.into(),
                });
            }
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadEntry {
    pub id: u64,
    pub url: String,
    pub destination: String,
    pub status: DownloadStatus,
    pub is_private: bool,
    pub downloaded_size: u64,
    pub total_size: Option<u64>,
    pub can_resume: bool,
    pub can_retry: bool,
    pub waiting_to_retry: bool,
    pub bytes_per_second: u64,
    pub error: Option<String>,
}

impl Wire for DownloadEntry {
    const MIN_SIZE: usize = <u64 as Wire>::MIN_SIZE
        + <String as Wire>::MIN_SIZE
        + <String as Wire>::MIN_SIZE
        + <DownloadStatus as Wire>::MIN_SIZE
        + <bool as Wire>::MIN_SIZE
        + <u64 as Wire>::MIN_SIZE
        + <Option<u64> as Wire>::MIN_SIZE
        + <bool as Wire>::MIN_SIZE
        + <bool as Wire>::MIN_SIZE
        + <bool as Wire>::MIN_SIZE
        + <u64 as Wire>::MIN_SIZE
        + <Option<String> as Wire>::MIN_SIZE;

    fn encode(&self, out: &mut Vec<u8>) {
        self.id.encode(out);
        self.url.encode(out);
        self.destination.encode(out);
        self.status.encode(out);
        self.is_private.encode(out);
        self.downloaded_size.encode(out);
        self.total_size.encode(out);
        self.can_resume.encode(out);
        self.can_retry.encode(out);
        self.waiting_to_retry.encode(out);
        self.bytes_per_second.encode(out);
        self.error.encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let id = Wire::decode(reader)?;
        let url = Wire::decode(reader)?;
        let destination = Wire::decode(reader)?;
        let status = Wire::decode(reader)?;
        let is_private = Wire::decode(reader)?;
        let downloaded_size = Wire::decode(reader)?;
        let total_size = Wire::decode(reader)?;
        let can_resume = Wire::decode(reader)?;
        let can_retry = Wire::decode(reader)?;
        let waiting_to_retry = Wire::decode(reader)?;
        let bytes_per_second = Wire::decode(reader)?;
        let error = Wire::decode(reader)?;
        Ok(Self {
            id,
            url,
            destination,
            status,
            is_private,
            downloaded_size,
            total_size,
            can_resume,
            can_retry,
            waiting_to_retry,
            bytes_per_second,
            error,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryEntry {
    pub url: String,
    pub title: String,
    pub visit_count: i64,
    pub last_visited_unix: i64,
}

impl Wire for HistoryEntry {
    const MIN_SIZE: usize = <String as Wire>::MIN_SIZE
        + <String as Wire>::MIN_SIZE
        + <i64 as Wire>::MIN_SIZE
        + <i64 as Wire>::MIN_SIZE;

    fn encode(&self, out: &mut Vec<u8>) {
        self.url.encode(out);
        self.title.encode(out);
        self.visit_count.encode(out);
        self.last_visited_unix.encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let url = Wire::decode(reader)?;
        let title = Wire::decode(reader)?;
        let visit_count = Wire::decode(reader)?;
        let last_visited_unix = Wire::decode(reader)?;
        Ok(Self {
            url,
            title,
            visit_count,
            last_visited_unix,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutocompleteSource {
    History,
    Search,
}

impl Wire for AutocompleteSource {
    const MIN_SIZE: usize = 1;

    fn encode(&self, out: &mut Vec<u8>) {
        (*self as u8).encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(match u8::decode(reader)? {
            0 => Self::History,
            1 => Self::Search,
            tag => {
                return Err(DecodeError::UnknownTag {
                    what: "AutocompleteSource",
                    tag: tag.into(),
                });
            }
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutocompleteEntry {
    pub url: String,
    pub title: String,
    pub subtitle: String,
    pub source: AutocompleteSource,
}

impl Wire for AutocompleteEntry {
    const MIN_SIZE: usize = <String as Wire>::MIN_SIZE
        + <String as Wire>::MIN_SIZE
        + <String as Wire>::MIN_SIZE
        + <AutocompleteSource as Wire>::MIN_SIZE;

    fn encode(&self, out: &mut Vec<u8>) {
        self.url.encode(out);
        self.title.encode(out);
        self.subtitle.encode(out);
        self.source.encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let url = Wire::decode(reader)?;
        let title = Wire::decode(reader)?;
        let subtitle = Wire::decode(reader)?;
        let source = Wire::decode(reader)?;
        Ok(Self {
            url,
            title,
            subtitle,
            source,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CreateViewOptions {
    pub url: String,
    pub viewport: ViewportSize,
    pub private: bool,
    pub opener: Option<ViewId>,
    /// From `SnapshotView`: brings back the history, the scroll position and
    /// what was typed. The view opens `url` when it can't be used.
    pub state: Option<Vec<u8>>,
}

impl Wire for CreateViewOptions {
    const MIN_SIZE: usize = <String as Wire>::MIN_SIZE
        + <ViewportSize as Wire>::MIN_SIZE
        + <bool as Wire>::MIN_SIZE
        + <Option<ViewId> as Wire>::MIN_SIZE
        + <Option<Vec<u8>> as Wire>::MIN_SIZE;

    fn encode(&self, out: &mut Vec<u8>) {
        self.url.encode(out);
        self.viewport.encode(out);
        self.private.encode(out);
        self.opener.encode(out);
        self.state.encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let url = Wire::decode(reader)?;
        let viewport = Wire::decode(reader)?;
        let private = Wire::decode(reader)?;
        let opener = Wire::decode(reader)?;
        let state = Wire::decode(reader)?;
        Ok(Self {
            url,
            viewport,
            private,
            opener,
            state,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenshotArea {
    Visible,
    FullPage,
}

impl Wire for ScreenshotArea {
    const MIN_SIZE: usize = 1;

    fn encode(&self, out: &mut Vec<u8>) {
        (*self as u8).encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(match u8::decode(reader)? {
            0 => Self::Visible,
            1 => Self::FullPage,
            tag => {
                return Err(DecodeError::UnknownTag {
                    what: "ScreenshotArea",
                    tag: tag.into(),
                });
            }
        })
    }
}

/// Paper sizes and margins are in millimeters.
#[derive(Debug, Clone, PartialEq)]
pub struct PrintOptions {
    pub path: String,
    pub paper_width: f32,
    pub paper_height: f32,
    pub margin_top: f32,
    pub margin_right: f32,
    pub margin_bottom: f32,
    pub margin_left: f32,
    pub landscape: bool,
    pub scale: f32,
    pub backgrounds: bool,
}

impl Wire for PrintOptions {
    const MIN_SIZE: usize = <String as Wire>::MIN_SIZE
        + <f32 as Wire>::MIN_SIZE
        + <f32 as Wire>::MIN_SIZE
        + <f32 as Wire>::MIN_SIZE
        + <f32 as Wire>::MIN_SIZE
        + <f32 as Wire>::MIN_SIZE
        + <f32 as Wire>::MIN_SIZE
        + <bool as Wire>::MIN_SIZE
        + <f32 as Wire>::MIN_SIZE
        + <bool as Wire>::MIN_SIZE;

    fn encode(&self, out: &mut Vec<u8>) {
        self.path.encode(out);
        self.paper_width.encode(out);
        self.paper_height.encode(out);
        self.margin_top.encode(out);
        self.margin_right.encode(out);
        self.margin_bottom.encode(out);
        self.margin_left.encode(out);
        self.landscape.encode(out);
        self.scale.encode(out);
        self.backgrounds.encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let path = Wire::decode(reader)?;
        let paper_width = Wire::decode(reader)?;
        let paper_height = Wire::decode(reader)?;
        let margin_top = Wire::decode(reader)?;
        let margin_right = Wire::decode(reader)?;
        let margin_bottom = Wire::decode(reader)?;
        let margin_left = Wire::decode(reader)?;
        let landscape = Wire::decode(reader)?;
        let scale = Wire::decode(reader)?;
        let backgrounds = Wire::decode(reader)?;
        Ok(Self {
            path,
            paper_width,
            paper_height,
            margin_top,
            margin_right,
            margin_bottom,
            margin_left,
            landscape,
            scale,
            backgrounds,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectItem {
    /// Unique in this list, for the answer.
    pub id: u32,
    pub label: String,
    /// The label of the group it is in, or empty.
    pub group: String,
    pub selected: bool,
    pub disabled: bool,
}

impl Wire for SelectItem {
    const MIN_SIZE: usize = <u32 as Wire>::MIN_SIZE
        + <String as Wire>::MIN_SIZE
        + <String as Wire>::MIN_SIZE
        + <bool as Wire>::MIN_SIZE
        + <bool as Wire>::MIN_SIZE;

    fn encode(&self, out: &mut Vec<u8>) {
        self.id.encode(out);
        self.label.encode(out);
        self.group.encode(out);
        self.selected.encode(out);
        self.disabled.encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let id = Wire::decode(reader)?;
        let label = Wire::decode(reader)?;
        let group = Wire::decode(reader)?;
        let selected = Wire::decode(reader)?;
        let disabled = Wire::decode(reader)?;
        Ok(Self {
            id,
            label,
            group,
            selected,
            disabled,
        })
    }
}

/// A page opened a `<select>`. The rectangle is in page points.
#[derive(Debug, Clone, PartialEq)]
pub struct SelectRequest {
    pub view_id: ViewId,
    pub x: f32,
    pub y: f32,
    pub min_width: f32,
    pub items: Vec<SelectItem>,
}

impl Wire for SelectRequest {
    const MIN_SIZE: usize = <ViewId as Wire>::MIN_SIZE
        + <f32 as Wire>::MIN_SIZE
        + <f32 as Wire>::MIN_SIZE
        + <f32 as Wire>::MIN_SIZE
        + <Vec<SelectItem> as Wire>::MIN_SIZE;

    fn encode(&self, out: &mut Vec<u8>) {
        self.view_id.encode(out);
        self.x.encode(out);
        self.y.encode(out);
        self.min_width.encode(out);
        self.items.encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let view_id = Wire::decode(reader)?;
        let x = Wire::decode(reader)?;
        let y = Wire::decode(reader)?;
        let min_width = Wire::decode(reader)?;
        let items = Wire::decode(reader)?;
        Ok(Self {
            view_id,
            x,
            y,
            min_width,
            items,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DateInputKind {
    Date,
    Time,
    DateTime,
    Month,
    Week,
}

impl Wire for DateInputKind {
    const MIN_SIZE: usize = 1;

    fn encode(&self, out: &mut Vec<u8>) {
        (*self as u8).encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(match u8::decode(reader)? {
            0 => Self::Date,
            1 => Self::Time,
            2 => Self::DateTime,
            3 => Self::Month,
            4 => Self::Week,
            tag => {
                return Err(DecodeError::UnknownTag {
                    what: "DateInputKind",
                    tag: tag.into(),
                });
            }
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DateRequest {
    pub view_id: ViewId,
    pub kind: DateInputKind,
    /// The value as the page holds it, such as `2026-12-29`.
    pub value: String,
    pub min: String,
    pub max: String,
}

impl Wire for DateRequest {
    const MIN_SIZE: usize = <ViewId as Wire>::MIN_SIZE
        + <DateInputKind as Wire>::MIN_SIZE
        + <String as Wire>::MIN_SIZE
        + <String as Wire>::MIN_SIZE
        + <String as Wire>::MIN_SIZE;

    fn encode(&self, out: &mut Vec<u8>) {
        self.view_id.encode(out);
        self.kind.encode(out);
        self.value.encode(out);
        self.min.encode(out);
        self.max.encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let view_id = Wire::decode(reader)?;
        let kind = Wire::decode(reader)?;
        let value = Wire::decode(reader)?;
        let min = Wire::decode(reader)?;
        let max = Wire::decode(reader)?;
        Ok(Self {
            view_id,
            kind,
            value,
            min,
            max,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaCommand {
    Play,
    Pause,
    Previous,
    Next,
}

impl Wire for MediaCommand {
    const MIN_SIZE: usize = 1;

    fn encode(&self, out: &mut Vec<u8>) {
        (*self as u8).encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(match u8::decode(reader)? {
            0 => Self::Play,
            1 => Self::Pause,
            2 => Self::Previous,
            3 => Self::Next,
            tag => {
                return Err(DecodeError::UnknownTag {
                    what: "MediaCommand",
                    tag: tag.into(),
                });
            }
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaInfo {
    pub view_id: ViewId,
    pub title: String,
    pub artist: String,
    pub playing: bool,
    pub can_previous: bool,
    pub can_next: bool,
}

impl Wire for MediaInfo {
    const MIN_SIZE: usize = <ViewId as Wire>::MIN_SIZE
        + <String as Wire>::MIN_SIZE
        + <String as Wire>::MIN_SIZE
        + <bool as Wire>::MIN_SIZE
        + <bool as Wire>::MIN_SIZE
        + <bool as Wire>::MIN_SIZE;

    fn encode(&self, out: &mut Vec<u8>) {
        self.view_id.encode(out);
        self.title.encode(out);
        self.artist.encode(out);
        self.playing.encode(out);
        self.can_previous.encode(out);
        self.can_next.encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let view_id = Wire::decode(reader)?;
        let title = Wire::decode(reader)?;
        let artist = Wire::decode(reader)?;
        let playing = Wire::decode(reader)?;
        let can_previous = Wire::decode(reader)?;
        let can_next = Wire::decode(reader)?;
        Ok(Self {
            view_id,
            title,
            artist,
            playing,
            can_previous,
            can_next,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Indicators {
    pub playing_audio: bool,
    pub muted: bool,
    pub camera: bool,
    pub microphone: bool,
    pub location: bool,
}

impl Wire for Indicators {
    const MIN_SIZE: usize = <bool as Wire>::MIN_SIZE
        + <bool as Wire>::MIN_SIZE
        + <bool as Wire>::MIN_SIZE
        + <bool as Wire>::MIN_SIZE
        + <bool as Wire>::MIN_SIZE;

    fn encode(&self, out: &mut Vec<u8>) {
        self.playing_audio.encode(out);
        self.muted.encode(out);
        self.camera.encode(out);
        self.microphone.encode(out);
        self.location.encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let playing_audio = Wire::decode(reader)?;
        let muted = Wire::decode(reader)?;
        let camera = Wire::decode(reader)?;
        let microphone = Wire::decode(reader)?;
        let location = Wire::decode(reader)?;
        Ok(Self {
            playing_audio,
            muted,
            camera,
            microphone,
            location,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryStep {
    pub url: String,
    pub title: String,
}

impl Wire for HistoryStep {
    const MIN_SIZE: usize = <String as Wire>::MIN_SIZE + <String as Wire>::MIN_SIZE;

    fn encode(&self, out: &mut Vec<u8>) {
        self.url.encode(out);
        self.title.encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let url = Wire::decode(reader)?;
        let title = Wire::decode(reader)?;
        Ok(Self { url, title })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Location {
    pub latitude: f64,
    pub longitude: f64,
    /// In meters, like the others.
    pub accuracy: f64,
    pub altitude: Option<f64>,
}

impl Wire for Location {
    const MIN_SIZE: usize = <f64 as Wire>::MIN_SIZE
        + <f64 as Wire>::MIN_SIZE
        + <f64 as Wire>::MIN_SIZE
        + <Option<f64> as Wire>::MIN_SIZE;

    fn encode(&self, out: &mut Vec<u8>) {
        self.latitude.encode(out);
        self.longitude.encode(out);
        self.accuracy.encode(out);
        self.altitude.encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let latitude = Wire::decode(reader)?;
        let longitude = Wire::decode(reader)?;
        let accuracy = Wire::decode(reader)?;
        let altitude = Wire::decode(reader)?;
        Ok(Self {
            latitude,
            longitude,
            accuracy,
            altitude,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocationError {
    Denied,
    Unavailable,
    Timeout,
}

impl Wire for LocationError {
    const MIN_SIZE: usize = 1;

    fn encode(&self, out: &mut Vec<u8>) {
        (*self as u8).encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(match u8::decode(reader)? {
            0 => Self::Denied,
            1 => Self::Unavailable,
            2 => Self::Timeout,
            tag => {
                return Err(DecodeError::UnknownTag {
                    what: "LocationError",
                    tag: tag.into(),
                });
            }
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageNotification {
    pub notification_id: u64,
    pub view_id: Option<ViewId>,
    pub origin: String,
    pub title: String,
    pub body: String,
}

impl Wire for PageNotification {
    const MIN_SIZE: usize = <u64 as Wire>::MIN_SIZE
        + <Option<ViewId> as Wire>::MIN_SIZE
        + <String as Wire>::MIN_SIZE
        + <String as Wire>::MIN_SIZE
        + <String as Wire>::MIN_SIZE;

    fn encode(&self, out: &mut Vec<u8>) {
        self.notification_id.encode(out);
        self.view_id.encode(out);
        self.origin.encode(out);
        self.title.encode(out);
        self.body.encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let notification_id = Wire::decode(reader)?;
        let view_id = Wire::decode(reader)?;
        let origin = Wire::decode(reader)?;
        let title = Wire::decode(reader)?;
        let body = Wire::decode(reader)?;
        Ok(Self {
            notification_id,
            view_id,
            origin,
            title,
            body,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ConnectionState {
    /// Not a network page.
    Internal,
    /// Encrypted and the certificate was accepted by the engine.
    Secure,
    /// Plain HTTP.
    NotSecure,
    /// The certificate was refused, or accepted by hand.
    BadCertificate,
    /// The engine did not say.
    #[default]
    Unknown,
}

impl Wire for ConnectionState {
    const MIN_SIZE: usize = 1;

    fn encode(&self, out: &mut Vec<u8>) {
        (*self as u8).encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(match u8::decode(reader)? {
            0 => Self::Internal,
            1 => Self::Secure,
            2 => Self::NotSecure,
            3 => Self::BadCertificate,
            4 => Self::Unknown,
            tag => {
                return Err(DecodeError::UnknownTag {
                    what: "ConnectionState",
                    tag: tag.into(),
                });
            }
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ConnectionInfo {
    pub state: ConnectionState,
    /// Such as `TLS 1.3`, or empty.
    pub protocol: String,
    pub cipher: String,
    pub http_version: String,
    pub subject: String,
    pub issuer: String,
    pub valid_from_unix: i64,
    pub valid_until_unix: i64,
    /// SHA-256 of the certificate as hex pairs, or empty.
    pub fingerprint: String,
    pub problem: String,
    /// The request went through a proxy.
    pub proxied: bool,
}

impl Wire for ConnectionInfo {
    const MIN_SIZE: usize = <ConnectionState as Wire>::MIN_SIZE
        + <String as Wire>::MIN_SIZE
        + <String as Wire>::MIN_SIZE
        + <String as Wire>::MIN_SIZE
        + <String as Wire>::MIN_SIZE
        + <String as Wire>::MIN_SIZE
        + <i64 as Wire>::MIN_SIZE
        + <i64 as Wire>::MIN_SIZE
        + <String as Wire>::MIN_SIZE
        + <String as Wire>::MIN_SIZE
        + <bool as Wire>::MIN_SIZE;

    fn encode(&self, out: &mut Vec<u8>) {
        self.state.encode(out);
        self.protocol.encode(out);
        self.cipher.encode(out);
        self.http_version.encode(out);
        self.subject.encode(out);
        self.issuer.encode(out);
        self.valid_from_unix.encode(out);
        self.valid_until_unix.encode(out);
        self.fingerprint.encode(out);
        self.problem.encode(out);
        self.proxied.encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let state = Wire::decode(reader)?;
        let protocol = Wire::decode(reader)?;
        let cipher = Wire::decode(reader)?;
        let http_version = Wire::decode(reader)?;
        let subject = Wire::decode(reader)?;
        let issuer = Wire::decode(reader)?;
        let valid_from_unix = Wire::decode(reader)?;
        let valid_until_unix = Wire::decode(reader)?;
        let fingerprint = Wire::decode(reader)?;
        let problem = Wire::decode(reader)?;
        let proxied = Wire::decode(reader)?;
        Ok(Self {
            state,
            protocol,
            cipher,
            http_version,
            subject,
            issuer,
            valid_from_unix,
            valid_until_unix,
            fingerprint,
            problem,
            proxied,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionSetting {
    Ask,
    Allow,
    Block,
}

impl Wire for PermissionSetting {
    const MIN_SIZE: usize = 1;

    fn encode(&self, out: &mut Vec<u8>) {
        (*self as u8).encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(match u8::decode(reader)? {
            0 => Self::Ask,
            1 => Self::Allow,
            2 => Self::Block,
            tag => {
                return Err(DecodeError::UnknownTag {
                    what: "PermissionSetting",
                    tag: tag.into(),
                });
            }
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SitePermission {
    pub permission: PermissionKind,
    pub setting: PermissionSetting,
}

impl Wire for SitePermission {
    const MIN_SIZE: usize =
        <PermissionKind as Wire>::MIN_SIZE + <PermissionSetting as Wire>::MIN_SIZE;

    fn encode(&self, out: &mut Vec<u8>) {
        self.permission.encode(out);
        self.setting.encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let permission = Wire::decode(reader)?;
        let setting = Wire::decode(reader)?;
        Ok(Self {
            permission,
            setting,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SiteInfo {
    pub connection: ConnectionInfo,
    pub permissions: Vec<SitePermission>,
    pub cookies: u32,
    pub stored_bytes: u64,
}

impl Wire for SiteInfo {
    const MIN_SIZE: usize = <ConnectionInfo as Wire>::MIN_SIZE
        + <Vec<SitePermission> as Wire>::MIN_SIZE
        + <u32 as Wire>::MIN_SIZE
        + <u64 as Wire>::MIN_SIZE;

    fn encode(&self, out: &mut Vec<u8>) {
        self.connection.encode(out);
        self.permissions.encode(out);
        self.cookies.encode(out);
        self.stored_bytes.encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let connection = Wire::decode(reader)?;
        let permissions = Wire::decode(reader)?;
        let cookies = Wire::decode(reader)?;
        let stored_bytes = Wire::decode(reader)?;
        Ok(Self {
            connection,
            permissions,
            cookies,
            stored_bytes,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SiteData {
    /// Registrable domain.
    pub site: String,
    pub cookies: u32,
    pub stored_bytes: u64,
}

impl Wire for SiteData {
    const MIN_SIZE: usize =
        <String as Wire>::MIN_SIZE + <u32 as Wire>::MIN_SIZE + <u64 as Wire>::MIN_SIZE;

    fn encode(&self, out: &mut Vec<u8>) {
        self.site.encode(out);
        self.cookies.encode(out);
        self.stored_bytes.encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let site = Wire::decode(reader)?;
        let cookies = Wire::decode(reader)?;
        let stored_bytes = Wire::decode(reader)?;
        Ok(Self {
            site,
            cookies,
            stored_bytes,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockedHost {
    pub host: String,
    pub kind: String,
    pub count: u32,
}

impl Wire for BlockedHost {
    const MIN_SIZE: usize =
        <String as Wire>::MIN_SIZE + <String as Wire>::MIN_SIZE + <u32 as Wire>::MIN_SIZE;

    fn encode(&self, out: &mut Vec<u8>) {
        self.host.encode(out);
        self.kind.encode(out);
        self.count.encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let host = Wire::decode(reader)?;
        let kind = Wire::decode(reader)?;
        let count = Wire::decode(reader)?;
        Ok(Self { host, kind, count })
    }
}

/// `bytes` empty keeps the contents that are there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockList {
    /// ASCII letters, digits and `-`.
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub bytes: Vec<u8>,
}

impl Wire for BlockList {
    const MIN_SIZE: usize = <String as Wire>::MIN_SIZE
        + <String as Wire>::MIN_SIZE
        + <bool as Wire>::MIN_SIZE
        + <Vec<u8> as Wire>::MIN_SIZE;

    fn encode(&self, out: &mut Vec<u8>) {
        self.id.encode(out);
        self.name.encode(out);
        self.enabled.encode(out);
        self.bytes.encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let id = Wire::decode(reader)?;
        let name = Wire::decode(reader)?;
        let enabled = Wire::decode(reader)?;
        let bytes = Wire::decode(reader)?;
        Ok(Self {
            id,
            name,
            enabled,
            bytes,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ProxyMode {
    /// What the desktop says.
    #[default]
    System,
    None,
    Manual,
    /// Proxy auto-config address.
    Script,
}

impl Wire for ProxyMode {
    const MIN_SIZE: usize = 1;

    fn encode(&self, out: &mut Vec<u8>) {
        (*self as u8).encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(match u8::decode(reader)? {
            0 => Self::System,
            1 => Self::None,
            2 => Self::Manual,
            3 => Self::Script,
            tag => {
                return Err(DecodeError::UnknownTag {
                    what: "ProxyMode",
                    tag: tag.into(),
                });
            }
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ProxyOptions {
    pub mode: ProxyMode,
    /// `http://`, `https://`, `socks5://` with host and port, or the script address.
    pub url: String,
    pub username: String,
    pub password: String,
    /// Hosts that connect directly.
    pub bypass: Vec<String>,
}

impl Wire for ProxyOptions {
    const MIN_SIZE: usize = <ProxyMode as Wire>::MIN_SIZE
        + <String as Wire>::MIN_SIZE
        + <String as Wire>::MIN_SIZE
        + <String as Wire>::MIN_SIZE
        + <Vec<String> as Wire>::MIN_SIZE;

    fn encode(&self, out: &mut Vec<u8>) {
        self.mode.encode(out);
        self.url.encode(out);
        self.username.encode(out);
        self.password.encode(out);
        self.bypass.encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let mode = Wire::decode(reader)?;
        let url = Wire::decode(reader)?;
        let username = Wire::decode(reader)?;
        let password = Wire::decode(reader)?;
        let bypass = Wire::decode(reader)?;
        Ok(Self {
            mode,
            url,
            username,
            password,
            bypass,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DnsMode {
    #[default]
    System,
    OverTls,
    OverHttps,
}

impl Wire for DnsMode {
    const MIN_SIZE: usize = 1;

    fn encode(&self, out: &mut Vec<u8>) {
        (*self as u8).encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(match u8::decode(reader)? {
            0 => Self::System,
            1 => Self::OverTls,
            2 => Self::OverHttps,
            tag => {
                return Err(DecodeError::UnknownTag {
                    what: "DnsMode",
                    tag: tag.into(),
                });
            }
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AutoplayMode {
    Allow,
    #[default]
    BlockAudio,
    BlockAll,
}

impl Wire for AutoplayMode {
    const MIN_SIZE: usize = 1;

    fn encode(&self, out: &mut Vec<u8>) {
        (*self as u8).encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(match u8::decode(reader)? {
            0 => Self::Allow,
            1 => Self::BlockAudio,
            2 => Self::BlockAll,
            tag => {
                return Err(DecodeError::UnknownTag {
                    what: "AutoplayMode",
                    tag: tag.into(),
                });
            }
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PageScheme {
    #[default]
    Auto,
    Light,
    Dark,
}

impl Wire for PageScheme {
    const MIN_SIZE: usize = 1;

    fn encode(&self, out: &mut Vec<u8>) {
        (*self as u8).encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(match u8::decode(reader)? {
            0 => Self::Auto,
            1 => Self::Light,
            2 => Self::Dark,
            tag => {
                return Err(DecodeError::UnknownTag {
                    what: "PageScheme",
                    tag: tag.into(),
                });
            }
        })
    }
}

/// Every setting that lives in the engine. Sent whole, at start and on change.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Preferences {
    pub languages: Vec<String>,
    pub page_scheme: PageScheme,
    pub reduced_motion: bool,
    pub autoplay: AutoplayMode,
    pub block_popups: bool,
    pub global_privacy_control: bool,
    pub dns_mode: DnsMode,
    pub dns_server: String,
    pub javascript: bool,
    /// 1.0 is 100%.
    pub default_zoom: f64,
    pub report_logins: bool,
    pub content_blocking: bool,
}

impl Wire for Preferences {
    const MIN_SIZE: usize = <Vec<String> as Wire>::MIN_SIZE
        + <PageScheme as Wire>::MIN_SIZE
        + <bool as Wire>::MIN_SIZE
        + <AutoplayMode as Wire>::MIN_SIZE
        + <bool as Wire>::MIN_SIZE
        + <bool as Wire>::MIN_SIZE
        + <DnsMode as Wire>::MIN_SIZE
        + <String as Wire>::MIN_SIZE
        + <bool as Wire>::MIN_SIZE
        + <f64 as Wire>::MIN_SIZE
        + <bool as Wire>::MIN_SIZE
        + <bool as Wire>::MIN_SIZE;

    fn encode(&self, out: &mut Vec<u8>) {
        self.languages.encode(out);
        self.page_scheme.encode(out);
        self.reduced_motion.encode(out);
        self.autoplay.encode(out);
        self.block_popups.encode(out);
        self.global_privacy_control.encode(out);
        self.dns_mode.encode(out);
        self.dns_server.encode(out);
        self.javascript.encode(out);
        self.default_zoom.encode(out);
        self.report_logins.encode(out);
        self.content_blocking.encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let languages = Wire::decode(reader)?;
        let page_scheme = Wire::decode(reader)?;
        let reduced_motion = Wire::decode(reader)?;
        let autoplay = Wire::decode(reader)?;
        let block_popups = Wire::decode(reader)?;
        let global_privacy_control = Wire::decode(reader)?;
        let dns_mode = Wire::decode(reader)?;
        let dns_server = Wire::decode(reader)?;
        let javascript = Wire::decode(reader)?;
        let default_zoom = Wire::decode(reader)?;
        let report_logins = Wire::decode(reader)?;
        let content_blocking = Wire::decode(reader)?;
        Ok(Self {
            languages,
            page_scheme,
            reduced_motion,
            autoplay,
            block_popups,
            global_privacy_control,
            dns_mode,
            dns_server,
            javascript,
            default_zoom,
            report_logins,
            content_blocking,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClearDataOptions {
    /// Data used at or after this time; 0 clears everything.
    pub since_unix: i64,
    pub cookies_and_storage: bool,
    pub cache: bool,
    pub history: bool,
    pub downloads: bool,
}

impl Wire for ClearDataOptions {
    const MIN_SIZE: usize = <i64 as Wire>::MIN_SIZE
        + <bool as Wire>::MIN_SIZE
        + <bool as Wire>::MIN_SIZE
        + <bool as Wire>::MIN_SIZE
        + <bool as Wire>::MIN_SIZE;

    fn encode(&self, out: &mut Vec<u8>) {
        self.since_unix.encode(out);
        self.cookies_and_storage.encode(out);
        self.cache.encode(out);
        self.history.encode(out);
        self.downloads.encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let since_unix = Wire::decode(reader)?;
        let cookies_and_storage = Wire::decode(reader)?;
        let cache = Wire::decode(reader)?;
        let history = Wire::decode(reader)?;
        let downloads = Wire::decode(reader)?;
        Ok(Self {
            since_unix,
            cookies_and_storage,
            cache,
            history,
            downloads,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginKind {
    Login,
    SignUp,
    PasswordChange,
}

impl Wire for LoginKind {
    const MIN_SIZE: usize = 1;

    fn encode(&self, out: &mut Vec<u8>) {
        (*self as u8).encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(match u8::decode(reader)? {
            0 => Self::Login,
            1 => Self::SignUp,
            2 => Self::PasswordChange,
            tag => {
                return Err(DecodeError::UnknownTag {
                    what: "LoginKind",
                    tag: tag.into(),
                });
            }
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LoginField {
    pub view_id: ViewId,
    /// Names the document for `FillLogin`; opaque.
    pub document: String,
    pub origin: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub is_password: bool,
    pub is_new_password: bool,
    /// False when the page focused it by itself.
    pub by_user: bool,
}

impl Wire for LoginField {
    const MIN_SIZE: usize = <ViewId as Wire>::MIN_SIZE
        + <String as Wire>::MIN_SIZE
        + <String as Wire>::MIN_SIZE
        + <f32 as Wire>::MIN_SIZE
        + <f32 as Wire>::MIN_SIZE
        + <f32 as Wire>::MIN_SIZE
        + <f32 as Wire>::MIN_SIZE
        + <bool as Wire>::MIN_SIZE
        + <bool as Wire>::MIN_SIZE
        + <bool as Wire>::MIN_SIZE;

    fn encode(&self, out: &mut Vec<u8>) {
        self.view_id.encode(out);
        self.document.encode(out);
        self.origin.encode(out);
        self.x.encode(out);
        self.y.encode(out);
        self.width.encode(out);
        self.height.encode(out);
        self.is_password.encode(out);
        self.is_new_password.encode(out);
        self.by_user.encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let view_id = Wire::decode(reader)?;
        let document = Wire::decode(reader)?;
        let origin = Wire::decode(reader)?;
        let x = Wire::decode(reader)?;
        let y = Wire::decode(reader)?;
        let width = Wire::decode(reader)?;
        let height = Wire::decode(reader)?;
        let is_password = Wire::decode(reader)?;
        let is_new_password = Wire::decode(reader)?;
        let by_user = Wire::decode(reader)?;
        Ok(Self {
            view_id,
            document,
            origin,
            x,
            y,
            width,
            height,
            is_password,
            is_new_password,
            by_user,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubmittedLogin {
    pub view_id: ViewId,
    pub origin: String,
    pub kind: LoginKind,
    pub username: String,
    pub password: String,
}

impl Wire for SubmittedLogin {
    const MIN_SIZE: usize = <ViewId as Wire>::MIN_SIZE
        + <String as Wire>::MIN_SIZE
        + <LoginKind as Wire>::MIN_SIZE
        + <String as Wire>::MIN_SIZE
        + <String as Wire>::MIN_SIZE;

    fn encode(&self, out: &mut Vec<u8>) {
        self.view_id.encode(out);
        self.origin.encode(out);
        self.kind.encode(out);
        self.username.encode(out);
        self.password.encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let view_id = Wire::decode(reader)?;
        let origin = Wire::decode(reader)?;
        let kind = Wire::decode(reader)?;
        let username = Wire::decode(reader)?;
        let password = Wire::decode(reader)?;
        Ok(Self {
            view_id,
            origin,
            kind,
            username,
            password,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProcessInfo {
    pub pid: u32,
    pub kind: String,
    pub title: String,
    pub memory_bytes: u64,
    pub cpu_percent: f32,
    pub views: Vec<u64>,
}

impl Wire for ProcessInfo {
    const MIN_SIZE: usize = <u32 as Wire>::MIN_SIZE
        + <String as Wire>::MIN_SIZE
        + <String as Wire>::MIN_SIZE
        + <u64 as Wire>::MIN_SIZE
        + <f32 as Wire>::MIN_SIZE
        + <Vec<u64> as Wire>::MIN_SIZE;

    fn encode(&self, out: &mut Vec<u8>) {
        self.pid.encode(out);
        self.kind.encode(out);
        self.title.encode(out);
        self.memory_bytes.encode(out);
        self.cpu_percent.encode(out);
        self.views.encode(out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let pid = Wire::decode(reader)?;
        let kind = Wire::decode(reader)?;
        let title = Wire::decode(reader)?;
        let memory_bytes = Wire::decode(reader)?;
        let cpu_percent = Wire::decode(reader)?;
        let views = Wire::decode(reader)?;
        Ok(Self {
            pid,
            kind,
            title,
            memory_bytes,
            cpu_percent,
            views,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineReply {
    Empty,
    ViewCreated { view_id: ViewId },
}

impl Wire for EngineReply {
    const MIN_SIZE: usize = 1;

    fn encode(&self, out: &mut Vec<u8>) {
        match self {
            Self::Empty => 0u8.encode(out),
            Self::ViewCreated { view_id } => {
                1u8.encode(out);
                view_id.encode(out);
            }
        }
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(match u8::decode(reader)? {
            0 => Self::Empty,
            1 => {
                let view_id = Wire::decode(reader)?;
                Self::ViewCreated { view_id }
            }
            tag => {
                return Err(DecodeError::UnknownTag {
                    what: "EngineReply",
                    tag: tag.into(),
                });
            }
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum EngineCommand {
    CreateView {
        request_id: RequestId,
        options: CreateViewOptions,
    },
    CloseView {
        request_id: RequestId,
        view_id: ViewId,
    },
    Navigate {
        request_id: RequestId,
        view_id: ViewId,
        url: String,
    },
    Reload {
        request_id: RequestId,
        view_id: ViewId,
    },
    Stop {
        request_id: RequestId,
        view_id: ViewId,
    },
    GoBack {
        request_id: RequestId,
        view_id: ViewId,
    },
    GoForward {
        request_id: RequestId,
        view_id: ViewId,
    },
    /// Moves through the session history: -1 is one entry back, 1 is one forward.
    Traverse {
        request_id: RequestId,
        view_id: ViewId,
        delta: i32,
    },
    Resize {
        request_id: RequestId,
        view_id: ViewId,
        viewport: ViewportSize,
    },
    ReleaseFrame {
        request_id: RequestId,
        view_id: ViewId,
        frame_id: FrameId,
    },
    AnswerPopup {
        request_id: RequestId,
        popup_id: RequestId,
        accept: bool,
    },
    MouseInput {
        request_id: RequestId,
        view_id: ViewId,
        event: MouseInput,
    },
    KeyInput {
        request_id: RequestId,
        view_id: ViewId,
        event: KeyInput,
    },
    TextInput {
        request_id: RequestId,
        view_id: ViewId,
        event: TextInputEvent,
    },
    SetFocus {
        request_id: RequestId,
        view_id: ViewId,
        focused: bool,
    },
    SetVisible {
        request_id: RequestId,
        view_id: ViewId,
        visible: bool,
    },
    SetClipboardText {
        request_id: RequestId,
        text: String,
    },
    CopySelection {
        request_id: RequestId,
        view_id: ViewId,
    },
    CutSelection {
        request_id: RequestId,
        view_id: ViewId,
    },
    PasteFromClipboard {
        request_id: RequestId,
        view_id: ViewId,
    },
    AnswerDialog {
        request_id: RequestId,
        dialog_id: RequestId,
        accept: bool,
        text: Option<String>,
    },
    AnswerClipboardRead {
        request_id: RequestId,
        read_id: ClipboardReadId,
        accept: bool,
    },
    FindInPage {
        request_id: RequestId,
        view_id: ViewId,
        query: String,
    },
    FindNext {
        request_id: RequestId,
        view_id: ViewId,
    },
    FindPrevious {
        request_id: RequestId,
        view_id: ViewId,
    },
    FindEnd {
        request_id: RequestId,
        view_id: ViewId,
    },
    ZoomIn {
        request_id: RequestId,
        view_id: ViewId,
    },
    ZoomOut {
        request_id: RequestId,
        view_id: ViewId,
    },
    ZoomReset {
        request_id: RequestId,
        view_id: ViewId,
    },
    ContextMenuAction {
        request_id: RequestId,
        view_id: ViewId,
        action: ContextMenuAction,
    },
    ExtensionContextMenuClick {
        request_id: RequestId,
        view_id: ViewId,
        item_id: u64,
        modifiers: u32,
    },
    DownloadUrl {
        request_id: RequestId,
        view_id: ViewId,
        url: String,
        prompt_for_path: bool,
    },
    AnswerPermission {
        request_id: RequestId,
        permission_id: PermissionId,
        outcome: PermissionOutcome,
    },
    AnswerAuthentication {
        request_id: RequestId,
        auth_id: AuthId,
        accept: bool,
        username: String,
        password: String,
    },
    AnswerFilePicker {
        request_id: RequestId,
        picker_id: FilePickerId,
        paths: Vec<String>,
    },
    AnswerDownloadPath {
        request_id: RequestId,
        path_id: DownloadPathId,
        path: Option<String>,
    },
    DownloadAction {
        request_id: RequestId,
        download_id: u64,
        action: DownloadAction,
    },
    SyncDownloads {
        request_id: RequestId,
    },
    HistoryList {
        request_id: RequestId,
        query: String,
        offset: u32,
        limit: u32,
    },
    HistoryRemove {
        request_id: RequestId,
        url: String,
    },
    ConfigureSearch {
        request_id: RequestId,
        engine: String,
        suggestions: bool,
    },
    AutocompleteQuery {
        request_id: RequestId,
        query: String,
        limit: u32,
    },
    ConfigurePresentationGpu {
        request_id: RequestId,
        render_node: Option<(u32, u32)>,
        modifiers: Vec<u64>,
        enable: bool,
    },
    SetViewCpuFrames {
        request_id: RequestId,
        view_id: ViewId,
        use_cpu: bool,
    },
    ExtensionsList {
        request_id: RequestId,
        view_id: Option<ViewId>,
    },
    /// `unattended` is for a package Solene chose itself. It is added without a
    /// question if its store signed it, and the reply tells whether that worked. An
    /// update that wants more than before still asks.
    ExtensionInstall {
        request_id: RequestId,
        path: String,
        unattended: bool,
    },
    /// The extension that took over the passwords before this start, which
    /// `ExtensionsState` named as `password_manager`.
    RestorePasswordManager {
        request_id: RequestId,
        extension_id: String,
    },
    AnswerExtensionInstall {
        request_id: RequestId,
        prompt_id: u64,
        accept: bool,
    },
    AnswerExtensionPermission {
        request_id: RequestId,
        prompt_id: u64,
        accept: bool,
    },
    ExtensionSetEnabled {
        request_id: RequestId,
        extension_id: String,
        enabled: bool,
    },
    ExtensionRemove {
        request_id: RequestId,
        extension_id: String,
    },
    ExtensionSetPrivateAllowed {
        request_id: RequestId,
        extension_id: String,
        allowed: bool,
    },
    ExtensionSetPinned {
        request_id: RequestId,
        extension_id: String,
        pinned: bool,
    },
    ExtensionSetAllowUnsigned {
        request_id: RequestId,
        enabled: bool,
    },
    ExtensionClickAction {
        request_id: RequestId,
        view_id: ViewId,
        extension_id: String,
    },
    ExtensionOpenOptions {
        request_id: RequestId,
        view_id: ViewId,
        extension_id: String,
    },
    ExtensionToggleSidebar {
        request_id: RequestId,
        view_id: ViewId,
        extension_id: String,
    },
    ExtensionDispatchShortcut {
        request_id: RequestId,
        view_id: ViewId,
        shortcut: String,
    },
    ExtensionReserveShortcuts {
        request_id: RequestId,
        shortcuts_json: String,
    },
    ExtensionClosePopup {
        request_id: RequestId,
        view_id: ViewId,
    },
    ExtensionWindowReport {
        request_id: RequestId,
        json: String,
    },
    ExtensionWindowRequestDone {
        request_id: RequestId,
        window_request_id: u64,
        error: String,
        window_key: u64,
        has_window_key: bool,
    },
    /// Reloads without the cache.
    HardReload {
        request_id: RequestId,
        view_id: ViewId,
    },
    SetZoom {
        request_id: RequestId,
        view_id: ViewId,
        /// 1.0 is 100%.
        zoom: f64,
    },
    SetMuted {
        request_id: RequestId,
        view_id: ViewId,
        muted: bool,
    },
    /// 0.0 to 1.0, besides mute.
    SetVolume {
        request_id: RequestId,
        view_id: ViewId,
        volume: f64,
    },
    MediaCommand {
        request_id: RequestId,
        view_id: ViewId,
        action: MediaCommand,
    },
    /// The user closes the window of a video, to stop it or to go on in its tab.
    /// `CloseView` for such a view stops the video too.
    CloseVideoWindow {
        request_id: RequestId,
        view_id: ViewId,
        keep_playing: bool,
    },
    /// Leaves page fullscreen after the user pressed Escape or F11.
    ExitFullscreen {
        request_id: RequestId,
        view_id: ViewId,
    },
    /// Answers `ScreenshotReady`.
    Screenshot {
        request_id: RequestId,
        view_id: ViewId,
        area: ScreenshotArea,
        /// Page points relative to the document: x, y, width, height. Wins over `area`.
        rect: Option<(f32, f32, f32, f32)>,
    },
    /// A small picture of what the view shows, `width` by at most `height` pixels.
    /// What does not fit is cut off at the bottom. Works for CPU and GPU frames, but
    /// not for a hidden view: take it before hiding. Answers `ThumbnailReady`.
    Thumbnail {
        request_id: RequestId,
        view_id: ViewId,
        width: u32,
        height: u32,
    },
    /// Replies when the file is written.
    PrintToPdf {
        request_id: RequestId,
        view_id: ViewId,
        options: PrintOptions,
    },
    /// Answers `PageSource`.
    GetPageSource {
        request_id: RequestId,
        view_id: ViewId,
    },
    /// Runs a script beside the page, out of its reach. Answers `ScriptResult`.
    RunScript {
        request_id: RequestId,
        view_id: ViewId,
        source: String,
    },
    /// Answers `ViewHistory`.
    GetViewHistory {
        request_id: RequestId,
        view_id: ViewId,
    },
    /// Answers `ViewSnapshot`.
    SnapshotView {
        request_id: RequestId,
        view_id: ViewId,
    },
    /// Closes a `<select>` with an item, or with nothing.
    AnswerSelect {
        request_id: RequestId,
        view_id: ViewId,
        id: Option<u32>,
    },
    /// `0xRRGGBB`. `done` false previews the color while the picker stays open.
    AnswerColor {
        request_id: RequestId,
        view_id: ViewId,
        color: Option<u32>,
        done: bool,
    },
    AnswerDate {
        request_id: RequestId,
        view_id: ViewId,
        value: Option<String>,
    },
    ClickNotification {
        request_id: RequestId,
        notification_id: u64,
    },
    CloseNotification {
        request_id: RequestId,
        notification_id: u64,
    },
    /// The answer to every `LocationRequested` so far.
    SetLocation {
        request_id: RequestId,
        location: Result<Location, LocationError>,
    },
    SetPreferences {
        request_id: RequestId,
        preferences: Preferences,
    },
    SetProxy {
        request_id: RequestId,
        proxy: ProxyOptions,
    },
    /// Answers `SiteInfoResult`.
    GetSiteInfo {
        request_id: RequestId,
        view_id: ViewId,
    },
    /// Counts for every tab in the session of this view: the private one or the normal one.
    SetSitePermission {
        request_id: RequestId,
        view_id: ViewId,
        origin: String,
        permission: PermissionKind,
        setting: PermissionSetting,
    },
    /// Answers `SiteDataResult`.
    ListSiteData {
        request_id: RequestId,
    },
    /// Forgets cookies and stored data of one registrable domain.
    ClearSite {
        request_id: RequestId,
        site: String,
    },
    ClearData {
        request_id: RequestId,
        options: ClearDataOptions,
    },
    /// Adds a filter list, replaces its contents, or switches it.
    SetBlockList {
        request_id: RequestId,
        list: BlockList,
    },
    RemoveBlockList {
        request_id: RequestId,
        id: String,
    },
    /// The user's own filter rules, one on each line.
    SetBlockRules {
        request_id: RequestId,
        rules: String,
    },
    SetBlockingForSite {
        request_id: RequestId,
        site: String,
        enabled: bool,
    },
    /// Loads something for Solene itself, such as a filter list. No cookies are
    /// sent. Answers `Fetched`.
    Fetch {
        request_id: RequestId,
        url: String,
        max_bytes: u32,
    },
    /// Like `Fetch`, into a new file at an absolute path, for what is too large to
    /// keep in memory. `Fetched` has no bytes then, and after a failure the file is
    /// gone.
    FetchFile {
        request_id: RequestId,
        url: String,
        max_bytes: u32,
        path: String,
    },
    FillLogin {
        request_id: RequestId,
        view_id: ViewId,
        document: String,
        origin: String,
        username: String,
        password: String,
    },
    /// Answers `Processes`.
    GetProcesses {
        request_id: RequestId,
    },
    EndProcess {
        request_id: RequestId,
        pid: u32,
    },
    /// Starts or stops the server for remote developer tools. Answers `DevTools`.
    SetDevTools {
        request_id: RequestId,
        enabled: bool,
    },
}

impl EngineCommand {
    /// The view this command is for. `None` when it targets no existing view.
    pub fn view_id(&self) -> Option<ViewId> {
        match self {
            Self::CloseView { view_id, .. }
            | Self::Navigate { view_id, .. }
            | Self::Reload { view_id, .. }
            | Self::Stop { view_id, .. }
            | Self::GoBack { view_id, .. }
            | Self::GoForward { view_id, .. }
            | Self::Traverse { view_id, .. }
            | Self::Resize { view_id, .. }
            | Self::ReleaseFrame { view_id, .. }
            | Self::MouseInput { view_id, .. }
            | Self::KeyInput { view_id, .. }
            | Self::TextInput { view_id, .. }
            | Self::SetFocus { view_id, .. }
            | Self::SetVisible { view_id, .. }
            | Self::CopySelection { view_id, .. }
            | Self::CutSelection { view_id, .. }
            | Self::PasteFromClipboard { view_id, .. }
            | Self::FindInPage { view_id, .. }
            | Self::FindNext { view_id, .. }
            | Self::FindPrevious { view_id, .. }
            | Self::FindEnd { view_id, .. }
            | Self::ZoomIn { view_id, .. }
            | Self::ZoomOut { view_id, .. }
            | Self::ZoomReset { view_id, .. }
            | Self::ContextMenuAction { view_id, .. }
            | Self::ExtensionContextMenuClick { view_id, .. }
            | Self::DownloadUrl { view_id, .. }
            | Self::SetViewCpuFrames { view_id, .. }
            | Self::ExtensionClickAction { view_id, .. }
            | Self::ExtensionOpenOptions { view_id, .. }
            | Self::ExtensionToggleSidebar { view_id, .. }
            | Self::ExtensionDispatchShortcut { view_id, .. }
            | Self::ExtensionClosePopup { view_id, .. }
            | Self::HardReload { view_id, .. }
            | Self::SetZoom { view_id, .. }
            | Self::SetMuted { view_id, .. }
            | Self::SetVolume { view_id, .. }
            | Self::MediaCommand { view_id, .. }
            | Self::CloseVideoWindow { view_id, .. }
            | Self::ExitFullscreen { view_id, .. }
            | Self::Screenshot { view_id, .. }
            | Self::Thumbnail { view_id, .. }
            | Self::PrintToPdf { view_id, .. }
            | Self::GetPageSource { view_id, .. }
            | Self::RunScript { view_id, .. }
            | Self::GetViewHistory { view_id, .. }
            | Self::SnapshotView { view_id, .. }
            | Self::AnswerSelect { view_id, .. }
            | Self::AnswerColor { view_id, .. }
            | Self::AnswerDate { view_id, .. }
            | Self::GetSiteInfo { view_id, .. }
            | Self::SetSitePermission { view_id, .. }
            | Self::FillLogin { view_id, .. } => Some(*view_id),
            Self::ExtensionsList { view_id, .. } => *view_id,
            _ => None,
        }
    }

    /// The ID its reply will carry.
    pub fn request_id(&self) -> Option<RequestId> {
        match self {
            Self::CreateView { request_id, .. }
            | Self::CloseView { request_id, .. }
            | Self::Navigate { request_id, .. }
            | Self::Reload { request_id, .. }
            | Self::Stop { request_id, .. }
            | Self::GoBack { request_id, .. }
            | Self::GoForward { request_id, .. }
            | Self::Traverse { request_id, .. }
            | Self::Resize { request_id, .. }
            | Self::ReleaseFrame { request_id, .. }
            | Self::AnswerPopup { request_id, .. }
            | Self::MouseInput { request_id, .. }
            | Self::KeyInput { request_id, .. }
            | Self::TextInput { request_id, .. }
            | Self::SetFocus { request_id, .. }
            | Self::SetVisible { request_id, .. }
            | Self::SetClipboardText { request_id, .. }
            | Self::CopySelection { request_id, .. }
            | Self::CutSelection { request_id, .. }
            | Self::PasteFromClipboard { request_id, .. }
            | Self::AnswerDialog { request_id, .. }
            | Self::AnswerClipboardRead { request_id, .. }
            | Self::FindInPage { request_id, .. }
            | Self::FindNext { request_id, .. }
            | Self::FindPrevious { request_id, .. }
            | Self::FindEnd { request_id, .. }
            | Self::ZoomIn { request_id, .. }
            | Self::ZoomOut { request_id, .. }
            | Self::ZoomReset { request_id, .. }
            | Self::ContextMenuAction { request_id, .. }
            | Self::ExtensionContextMenuClick { request_id, .. }
            | Self::DownloadUrl { request_id, .. }
            | Self::AnswerPermission { request_id, .. }
            | Self::AnswerAuthentication { request_id, .. }
            | Self::AnswerFilePicker { request_id, .. }
            | Self::AnswerDownloadPath { request_id, .. }
            | Self::DownloadAction { request_id, .. }
            | Self::SyncDownloads { request_id, .. }
            | Self::HistoryList { request_id, .. }
            | Self::HistoryRemove { request_id, .. }
            | Self::ConfigureSearch { request_id, .. }
            | Self::AutocompleteQuery { request_id, .. }
            | Self::ConfigurePresentationGpu { request_id, .. }
            | Self::SetViewCpuFrames { request_id, .. }
            | Self::ExtensionsList { request_id, .. }
            | Self::ExtensionInstall { request_id, .. }
            | Self::RestorePasswordManager { request_id, .. }
            | Self::AnswerExtensionInstall { request_id, .. }
            | Self::AnswerExtensionPermission { request_id, .. }
            | Self::ExtensionSetEnabled { request_id, .. }
            | Self::ExtensionRemove { request_id, .. }
            | Self::ExtensionSetPrivateAllowed { request_id, .. }
            | Self::ExtensionSetPinned { request_id, .. }
            | Self::ExtensionSetAllowUnsigned { request_id, .. }
            | Self::ExtensionClickAction { request_id, .. }
            | Self::ExtensionOpenOptions { request_id, .. }
            | Self::ExtensionToggleSidebar { request_id, .. }
            | Self::ExtensionDispatchShortcut { request_id, .. }
            | Self::ExtensionReserveShortcuts { request_id, .. }
            | Self::ExtensionClosePopup { request_id, .. }
            | Self::ExtensionWindowReport { request_id, .. }
            | Self::ExtensionWindowRequestDone { request_id, .. }
            | Self::HardReload { request_id, .. }
            | Self::SetZoom { request_id, .. }
            | Self::SetMuted { request_id, .. }
            | Self::SetVolume { request_id, .. }
            | Self::MediaCommand { request_id, .. }
            | Self::CloseVideoWindow { request_id, .. }
            | Self::ExitFullscreen { request_id, .. }
            | Self::Screenshot { request_id, .. }
            | Self::Thumbnail { request_id, .. }
            | Self::PrintToPdf { request_id, .. }
            | Self::GetPageSource { request_id, .. }
            | Self::RunScript { request_id, .. }
            | Self::GetViewHistory { request_id, .. }
            | Self::SnapshotView { request_id, .. }
            | Self::AnswerSelect { request_id, .. }
            | Self::AnswerColor { request_id, .. }
            | Self::AnswerDate { request_id, .. }
            | Self::ClickNotification { request_id, .. }
            | Self::CloseNotification { request_id, .. }
            | Self::SetLocation { request_id, .. }
            | Self::SetPreferences { request_id, .. }
            | Self::SetProxy { request_id, .. }
            | Self::GetSiteInfo { request_id, .. }
            | Self::SetSitePermission { request_id, .. }
            | Self::ListSiteData { request_id, .. }
            | Self::ClearSite { request_id, .. }
            | Self::ClearData { request_id, .. }
            | Self::SetBlockList { request_id, .. }
            | Self::RemoveBlockList { request_id, .. }
            | Self::SetBlockRules { request_id, .. }
            | Self::SetBlockingForSite { request_id, .. }
            | Self::Fetch { request_id, .. }
            | Self::FetchFile { request_id, .. }
            | Self::FillLogin { request_id, .. }
            | Self::GetProcesses { request_id, .. }
            | Self::EndProcess { request_id, .. }
            | Self::SetDevTools { request_id, .. } => Some(*request_id),
        }
    }

    /// Appends the wire form to `out`.
    pub fn encode(&self, out: &mut Vec<u8>) {
        match self {
            Self::CreateView {
                request_id,
                options,
            } => {
                0u16.encode(out);
                request_id.encode(out);
                options.encode(out);
            }
            Self::CloseView {
                request_id,
                view_id,
            } => {
                1u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
            }
            Self::Navigate {
                request_id,
                view_id,
                url,
            } => {
                2u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
                url.encode(out);
            }
            Self::Reload {
                request_id,
                view_id,
            } => {
                3u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
            }
            Self::Stop {
                request_id,
                view_id,
            } => {
                4u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
            }
            Self::GoBack {
                request_id,
                view_id,
            } => {
                5u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
            }
            Self::GoForward {
                request_id,
                view_id,
            } => {
                6u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
            }
            Self::Traverse {
                request_id,
                view_id,
                delta,
            } => {
                7u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
                delta.encode(out);
            }
            Self::Resize {
                request_id,
                view_id,
                viewport,
            } => {
                8u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
                viewport.encode(out);
            }
            Self::ReleaseFrame {
                request_id,
                view_id,
                frame_id,
            } => {
                9u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
                frame_id.encode(out);
            }
            Self::AnswerPopup {
                request_id,
                popup_id,
                accept,
            } => {
                10u16.encode(out);
                request_id.encode(out);
                popup_id.encode(out);
                accept.encode(out);
            }
            Self::MouseInput {
                request_id,
                view_id,
                event,
            } => {
                11u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
                event.encode(out);
            }
            Self::KeyInput {
                request_id,
                view_id,
                event,
            } => {
                12u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
                event.encode(out);
            }
            Self::TextInput {
                request_id,
                view_id,
                event,
            } => {
                13u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
                event.encode(out);
            }
            Self::SetFocus {
                request_id,
                view_id,
                focused,
            } => {
                14u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
                focused.encode(out);
            }
            Self::SetVisible {
                request_id,
                view_id,
                visible,
            } => {
                15u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
                visible.encode(out);
            }
            Self::SetClipboardText { request_id, text } => {
                16u16.encode(out);
                request_id.encode(out);
                text.encode(out);
            }
            Self::CopySelection {
                request_id,
                view_id,
            } => {
                17u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
            }
            Self::CutSelection {
                request_id,
                view_id,
            } => {
                18u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
            }
            Self::PasteFromClipboard {
                request_id,
                view_id,
            } => {
                19u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
            }
            Self::AnswerDialog {
                request_id,
                dialog_id,
                accept,
                text,
            } => {
                20u16.encode(out);
                request_id.encode(out);
                dialog_id.encode(out);
                accept.encode(out);
                text.encode(out);
            }
            Self::AnswerClipboardRead {
                request_id,
                read_id,
                accept,
            } => {
                21u16.encode(out);
                request_id.encode(out);
                read_id.encode(out);
                accept.encode(out);
            }
            Self::FindInPage {
                request_id,
                view_id,
                query,
            } => {
                22u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
                query.encode(out);
            }
            Self::FindNext {
                request_id,
                view_id,
            } => {
                23u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
            }
            Self::FindPrevious {
                request_id,
                view_id,
            } => {
                24u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
            }
            Self::FindEnd {
                request_id,
                view_id,
            } => {
                25u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
            }
            Self::ZoomIn {
                request_id,
                view_id,
            } => {
                26u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
            }
            Self::ZoomOut {
                request_id,
                view_id,
            } => {
                27u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
            }
            Self::ZoomReset {
                request_id,
                view_id,
            } => {
                28u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
            }
            Self::ContextMenuAction {
                request_id,
                view_id,
                action,
            } => {
                29u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
                action.encode(out);
            }
            Self::ExtensionContextMenuClick {
                request_id,
                view_id,
                item_id,
                modifiers,
            } => {
                30u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
                item_id.encode(out);
                modifiers.encode(out);
            }
            Self::DownloadUrl {
                request_id,
                view_id,
                url,
                prompt_for_path,
            } => {
                31u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
                url.encode(out);
                prompt_for_path.encode(out);
            }
            Self::AnswerPermission {
                request_id,
                permission_id,
                outcome,
            } => {
                32u16.encode(out);
                request_id.encode(out);
                permission_id.encode(out);
                outcome.encode(out);
            }
            Self::AnswerAuthentication {
                request_id,
                auth_id,
                accept,
                username,
                password,
            } => {
                33u16.encode(out);
                request_id.encode(out);
                auth_id.encode(out);
                accept.encode(out);
                username.encode(out);
                password.encode(out);
            }
            Self::AnswerFilePicker {
                request_id,
                picker_id,
                paths,
            } => {
                34u16.encode(out);
                request_id.encode(out);
                picker_id.encode(out);
                paths.encode(out);
            }
            Self::AnswerDownloadPath {
                request_id,
                path_id,
                path,
            } => {
                35u16.encode(out);
                request_id.encode(out);
                path_id.encode(out);
                path.encode(out);
            }
            Self::DownloadAction {
                request_id,
                download_id,
                action,
            } => {
                36u16.encode(out);
                request_id.encode(out);
                download_id.encode(out);
                action.encode(out);
            }
            Self::SyncDownloads { request_id } => {
                37u16.encode(out);
                request_id.encode(out);
            }
            Self::HistoryList {
                request_id,
                query,
                offset,
                limit,
            } => {
                38u16.encode(out);
                request_id.encode(out);
                query.encode(out);
                offset.encode(out);
                limit.encode(out);
            }
            Self::HistoryRemove { request_id, url } => {
                39u16.encode(out);
                request_id.encode(out);
                url.encode(out);
            }
            Self::ConfigureSearch {
                request_id,
                engine,
                suggestions,
            } => {
                40u16.encode(out);
                request_id.encode(out);
                engine.encode(out);
                suggestions.encode(out);
            }
            Self::AutocompleteQuery {
                request_id,
                query,
                limit,
            } => {
                41u16.encode(out);
                request_id.encode(out);
                query.encode(out);
                limit.encode(out);
            }
            Self::ConfigurePresentationGpu {
                request_id,
                render_node,
                modifiers,
                enable,
            } => {
                42u16.encode(out);
                request_id.encode(out);
                render_node.encode(out);
                modifiers.encode(out);
                enable.encode(out);
            }
            Self::SetViewCpuFrames {
                request_id,
                view_id,
                use_cpu,
            } => {
                43u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
                use_cpu.encode(out);
            }
            Self::ExtensionsList {
                request_id,
                view_id,
            } => {
                44u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
            }
            Self::ExtensionInstall {
                request_id,
                path,
                unattended,
            } => {
                45u16.encode(out);
                request_id.encode(out);
                path.encode(out);
                unattended.encode(out);
            }
            Self::RestorePasswordManager {
                request_id,
                extension_id,
            } => {
                46u16.encode(out);
                request_id.encode(out);
                extension_id.encode(out);
            }
            Self::AnswerExtensionInstall {
                request_id,
                prompt_id,
                accept,
            } => {
                47u16.encode(out);
                request_id.encode(out);
                prompt_id.encode(out);
                accept.encode(out);
            }
            Self::AnswerExtensionPermission {
                request_id,
                prompt_id,
                accept,
            } => {
                48u16.encode(out);
                request_id.encode(out);
                prompt_id.encode(out);
                accept.encode(out);
            }
            Self::ExtensionSetEnabled {
                request_id,
                extension_id,
                enabled,
            } => {
                49u16.encode(out);
                request_id.encode(out);
                extension_id.encode(out);
                enabled.encode(out);
            }
            Self::ExtensionRemove {
                request_id,
                extension_id,
            } => {
                50u16.encode(out);
                request_id.encode(out);
                extension_id.encode(out);
            }
            Self::ExtensionSetPrivateAllowed {
                request_id,
                extension_id,
                allowed,
            } => {
                51u16.encode(out);
                request_id.encode(out);
                extension_id.encode(out);
                allowed.encode(out);
            }
            Self::ExtensionSetPinned {
                request_id,
                extension_id,
                pinned,
            } => {
                52u16.encode(out);
                request_id.encode(out);
                extension_id.encode(out);
                pinned.encode(out);
            }
            Self::ExtensionSetAllowUnsigned {
                request_id,
                enabled,
            } => {
                53u16.encode(out);
                request_id.encode(out);
                enabled.encode(out);
            }
            Self::ExtensionClickAction {
                request_id,
                view_id,
                extension_id,
            } => {
                54u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
                extension_id.encode(out);
            }
            Self::ExtensionOpenOptions {
                request_id,
                view_id,
                extension_id,
            } => {
                55u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
                extension_id.encode(out);
            }
            Self::ExtensionToggleSidebar {
                request_id,
                view_id,
                extension_id,
            } => {
                56u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
                extension_id.encode(out);
            }
            Self::ExtensionDispatchShortcut {
                request_id,
                view_id,
                shortcut,
            } => {
                57u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
                shortcut.encode(out);
            }
            Self::ExtensionReserveShortcuts {
                request_id,
                shortcuts_json,
            } => {
                58u16.encode(out);
                request_id.encode(out);
                shortcuts_json.encode(out);
            }
            Self::ExtensionClosePopup {
                request_id,
                view_id,
            } => {
                59u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
            }
            Self::ExtensionWindowReport { request_id, json } => {
                60u16.encode(out);
                request_id.encode(out);
                json.encode(out);
            }
            Self::ExtensionWindowRequestDone {
                request_id,
                window_request_id,
                error,
                window_key,
                has_window_key,
            } => {
                61u16.encode(out);
                request_id.encode(out);
                window_request_id.encode(out);
                error.encode(out);
                window_key.encode(out);
                has_window_key.encode(out);
            }
            Self::HardReload {
                request_id,
                view_id,
            } => {
                62u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
            }
            Self::SetZoom {
                request_id,
                view_id,
                zoom,
            } => {
                63u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
                zoom.encode(out);
            }
            Self::SetMuted {
                request_id,
                view_id,
                muted,
            } => {
                64u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
                muted.encode(out);
            }
            Self::SetVolume {
                request_id,
                view_id,
                volume,
            } => {
                65u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
                volume.encode(out);
            }
            Self::MediaCommand {
                request_id,
                view_id,
                action,
            } => {
                66u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
                action.encode(out);
            }
            Self::CloseVideoWindow {
                request_id,
                view_id,
                keep_playing,
            } => {
                67u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
                keep_playing.encode(out);
            }
            Self::ExitFullscreen {
                request_id,
                view_id,
            } => {
                68u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
            }
            Self::Screenshot {
                request_id,
                view_id,
                area,
                rect,
            } => {
                69u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
                area.encode(out);
                rect.encode(out);
            }
            Self::Thumbnail {
                request_id,
                view_id,
                width,
                height,
            } => {
                70u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
                width.encode(out);
                height.encode(out);
            }
            Self::PrintToPdf {
                request_id,
                view_id,
                options,
            } => {
                71u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
                options.encode(out);
            }
            Self::GetPageSource {
                request_id,
                view_id,
            } => {
                72u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
            }
            Self::RunScript {
                request_id,
                view_id,
                source,
            } => {
                73u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
                source.encode(out);
            }
            Self::GetViewHistory {
                request_id,
                view_id,
            } => {
                74u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
            }
            Self::SnapshotView {
                request_id,
                view_id,
            } => {
                75u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
            }
            Self::AnswerSelect {
                request_id,
                view_id,
                id,
            } => {
                76u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
                id.encode(out);
            }
            Self::AnswerColor {
                request_id,
                view_id,
                color,
                done,
            } => {
                77u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
                color.encode(out);
                done.encode(out);
            }
            Self::AnswerDate {
                request_id,
                view_id,
                value,
            } => {
                78u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
                value.encode(out);
            }
            Self::ClickNotification {
                request_id,
                notification_id,
            } => {
                79u16.encode(out);
                request_id.encode(out);
                notification_id.encode(out);
            }
            Self::CloseNotification {
                request_id,
                notification_id,
            } => {
                80u16.encode(out);
                request_id.encode(out);
                notification_id.encode(out);
            }
            Self::SetLocation {
                request_id,
                location,
            } => {
                81u16.encode(out);
                request_id.encode(out);
                location.encode(out);
            }
            Self::SetPreferences {
                request_id,
                preferences,
            } => {
                82u16.encode(out);
                request_id.encode(out);
                preferences.encode(out);
            }
            Self::SetProxy { request_id, proxy } => {
                83u16.encode(out);
                request_id.encode(out);
                proxy.encode(out);
            }
            Self::GetSiteInfo {
                request_id,
                view_id,
            } => {
                84u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
            }
            Self::SetSitePermission {
                request_id,
                view_id,
                origin,
                permission,
                setting,
            } => {
                85u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
                origin.encode(out);
                permission.encode(out);
                setting.encode(out);
            }
            Self::ListSiteData { request_id } => {
                86u16.encode(out);
                request_id.encode(out);
            }
            Self::ClearSite { request_id, site } => {
                87u16.encode(out);
                request_id.encode(out);
                site.encode(out);
            }
            Self::ClearData {
                request_id,
                options,
            } => {
                88u16.encode(out);
                request_id.encode(out);
                options.encode(out);
            }
            Self::SetBlockList { request_id, list } => {
                89u16.encode(out);
                request_id.encode(out);
                list.encode(out);
            }
            Self::RemoveBlockList { request_id, id } => {
                90u16.encode(out);
                request_id.encode(out);
                id.encode(out);
            }
            Self::SetBlockRules { request_id, rules } => {
                91u16.encode(out);
                request_id.encode(out);
                rules.encode(out);
            }
            Self::SetBlockingForSite {
                request_id,
                site,
                enabled,
            } => {
                92u16.encode(out);
                request_id.encode(out);
                site.encode(out);
                enabled.encode(out);
            }
            Self::Fetch {
                request_id,
                url,
                max_bytes,
            } => {
                93u16.encode(out);
                request_id.encode(out);
                url.encode(out);
                max_bytes.encode(out);
            }
            Self::FetchFile {
                request_id,
                url,
                max_bytes,
                path,
            } => {
                94u16.encode(out);
                request_id.encode(out);
                url.encode(out);
                max_bytes.encode(out);
                path.encode(out);
            }
            Self::FillLogin {
                request_id,
                view_id,
                document,
                origin,
                username,
                password,
            } => {
                95u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
                document.encode(out);
                origin.encode(out);
                username.encode(out);
                password.encode(out);
            }
            Self::GetProcesses { request_id } => {
                96u16.encode(out);
                request_id.encode(out);
            }
            Self::EndProcess { request_id, pid } => {
                97u16.encode(out);
                request_id.encode(out);
                pid.encode(out);
            }
            Self::SetDevTools {
                request_id,
                enabled,
            } => {
                98u16.encode(out);
                request_id.encode(out);
                enabled.encode(out);
            }
        }
    }

    /// Reads one whole message.
    pub fn decode(message: &[u8]) -> Result<Self, DecodeError> {
        let mut reader = Reader::new(message);
        let value = Self::decode_from(&mut reader)?;
        reader.finish()?;
        Ok(value)
    }

    fn decode_from(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(match u16::decode(reader)? {
            0 => {
                let request_id = Wire::decode(reader)?;
                let options = Wire::decode(reader)?;
                Self::CreateView {
                    request_id,
                    options,
                }
            }
            1 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                Self::CloseView {
                    request_id,
                    view_id,
                }
            }
            2 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                let url = Wire::decode(reader)?;
                Self::Navigate {
                    request_id,
                    view_id,
                    url,
                }
            }
            3 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                Self::Reload {
                    request_id,
                    view_id,
                }
            }
            4 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                Self::Stop {
                    request_id,
                    view_id,
                }
            }
            5 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                Self::GoBack {
                    request_id,
                    view_id,
                }
            }
            6 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                Self::GoForward {
                    request_id,
                    view_id,
                }
            }
            7 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                let delta = Wire::decode(reader)?;
                Self::Traverse {
                    request_id,
                    view_id,
                    delta,
                }
            }
            8 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                let viewport = Wire::decode(reader)?;
                Self::Resize {
                    request_id,
                    view_id,
                    viewport,
                }
            }
            9 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                let frame_id = Wire::decode(reader)?;
                Self::ReleaseFrame {
                    request_id,
                    view_id,
                    frame_id,
                }
            }
            10 => {
                let request_id = Wire::decode(reader)?;
                let popup_id = Wire::decode(reader)?;
                let accept = Wire::decode(reader)?;
                Self::AnswerPopup {
                    request_id,
                    popup_id,
                    accept,
                }
            }
            11 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                let event = Wire::decode(reader)?;
                Self::MouseInput {
                    request_id,
                    view_id,
                    event,
                }
            }
            12 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                let event = Wire::decode(reader)?;
                Self::KeyInput {
                    request_id,
                    view_id,
                    event,
                }
            }
            13 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                let event = Wire::decode(reader)?;
                Self::TextInput {
                    request_id,
                    view_id,
                    event,
                }
            }
            14 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                let focused = Wire::decode(reader)?;
                Self::SetFocus {
                    request_id,
                    view_id,
                    focused,
                }
            }
            15 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                let visible = Wire::decode(reader)?;
                Self::SetVisible {
                    request_id,
                    view_id,
                    visible,
                }
            }
            16 => {
                let request_id = Wire::decode(reader)?;
                let text = Wire::decode(reader)?;
                Self::SetClipboardText { request_id, text }
            }
            17 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                Self::CopySelection {
                    request_id,
                    view_id,
                }
            }
            18 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                Self::CutSelection {
                    request_id,
                    view_id,
                }
            }
            19 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                Self::PasteFromClipboard {
                    request_id,
                    view_id,
                }
            }
            20 => {
                let request_id = Wire::decode(reader)?;
                let dialog_id = Wire::decode(reader)?;
                let accept = Wire::decode(reader)?;
                let text = Wire::decode(reader)?;
                Self::AnswerDialog {
                    request_id,
                    dialog_id,
                    accept,
                    text,
                }
            }
            21 => {
                let request_id = Wire::decode(reader)?;
                let read_id = Wire::decode(reader)?;
                let accept = Wire::decode(reader)?;
                Self::AnswerClipboardRead {
                    request_id,
                    read_id,
                    accept,
                }
            }
            22 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                let query = Wire::decode(reader)?;
                Self::FindInPage {
                    request_id,
                    view_id,
                    query,
                }
            }
            23 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                Self::FindNext {
                    request_id,
                    view_id,
                }
            }
            24 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                Self::FindPrevious {
                    request_id,
                    view_id,
                }
            }
            25 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                Self::FindEnd {
                    request_id,
                    view_id,
                }
            }
            26 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                Self::ZoomIn {
                    request_id,
                    view_id,
                }
            }
            27 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                Self::ZoomOut {
                    request_id,
                    view_id,
                }
            }
            28 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                Self::ZoomReset {
                    request_id,
                    view_id,
                }
            }
            29 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                let action = Wire::decode(reader)?;
                Self::ContextMenuAction {
                    request_id,
                    view_id,
                    action,
                }
            }
            30 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                let item_id = Wire::decode(reader)?;
                let modifiers = Wire::decode(reader)?;
                Self::ExtensionContextMenuClick {
                    request_id,
                    view_id,
                    item_id,
                    modifiers,
                }
            }
            31 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                let url = Wire::decode(reader)?;
                let prompt_for_path = Wire::decode(reader)?;
                Self::DownloadUrl {
                    request_id,
                    view_id,
                    url,
                    prompt_for_path,
                }
            }
            32 => {
                let request_id = Wire::decode(reader)?;
                let permission_id = Wire::decode(reader)?;
                let outcome = Wire::decode(reader)?;
                Self::AnswerPermission {
                    request_id,
                    permission_id,
                    outcome,
                }
            }
            33 => {
                let request_id = Wire::decode(reader)?;
                let auth_id = Wire::decode(reader)?;
                let accept = Wire::decode(reader)?;
                let username = Wire::decode(reader)?;
                let password = Wire::decode(reader)?;
                Self::AnswerAuthentication {
                    request_id,
                    auth_id,
                    accept,
                    username,
                    password,
                }
            }
            34 => {
                let request_id = Wire::decode(reader)?;
                let picker_id = Wire::decode(reader)?;
                let paths = Wire::decode(reader)?;
                Self::AnswerFilePicker {
                    request_id,
                    picker_id,
                    paths,
                }
            }
            35 => {
                let request_id = Wire::decode(reader)?;
                let path_id = Wire::decode(reader)?;
                let path = Wire::decode(reader)?;
                Self::AnswerDownloadPath {
                    request_id,
                    path_id,
                    path,
                }
            }
            36 => {
                let request_id = Wire::decode(reader)?;
                let download_id = Wire::decode(reader)?;
                let action = Wire::decode(reader)?;
                Self::DownloadAction {
                    request_id,
                    download_id,
                    action,
                }
            }
            37 => {
                let request_id = Wire::decode(reader)?;
                Self::SyncDownloads { request_id }
            }
            38 => {
                let request_id = Wire::decode(reader)?;
                let query = Wire::decode(reader)?;
                let offset = Wire::decode(reader)?;
                let limit = Wire::decode(reader)?;
                Self::HistoryList {
                    request_id,
                    query,
                    offset,
                    limit,
                }
            }
            39 => {
                let request_id = Wire::decode(reader)?;
                let url = Wire::decode(reader)?;
                Self::HistoryRemove { request_id, url }
            }
            40 => {
                let request_id = Wire::decode(reader)?;
                let engine = Wire::decode(reader)?;
                let suggestions = Wire::decode(reader)?;
                Self::ConfigureSearch {
                    request_id,
                    engine,
                    suggestions,
                }
            }
            41 => {
                let request_id = Wire::decode(reader)?;
                let query = Wire::decode(reader)?;
                let limit = Wire::decode(reader)?;
                Self::AutocompleteQuery {
                    request_id,
                    query,
                    limit,
                }
            }
            42 => {
                let request_id = Wire::decode(reader)?;
                let render_node = Wire::decode(reader)?;
                let modifiers = Wire::decode(reader)?;
                let enable = Wire::decode(reader)?;
                Self::ConfigurePresentationGpu {
                    request_id,
                    render_node,
                    modifiers,
                    enable,
                }
            }
            43 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                let use_cpu = Wire::decode(reader)?;
                Self::SetViewCpuFrames {
                    request_id,
                    view_id,
                    use_cpu,
                }
            }
            44 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                Self::ExtensionsList {
                    request_id,
                    view_id,
                }
            }
            45 => {
                let request_id = Wire::decode(reader)?;
                let path = Wire::decode(reader)?;
                let unattended = Wire::decode(reader)?;
                Self::ExtensionInstall {
                    request_id,
                    path,
                    unattended,
                }
            }
            46 => {
                let request_id = Wire::decode(reader)?;
                let extension_id = Wire::decode(reader)?;
                Self::RestorePasswordManager {
                    request_id,
                    extension_id,
                }
            }
            47 => {
                let request_id = Wire::decode(reader)?;
                let prompt_id = Wire::decode(reader)?;
                let accept = Wire::decode(reader)?;
                Self::AnswerExtensionInstall {
                    request_id,
                    prompt_id,
                    accept,
                }
            }
            48 => {
                let request_id = Wire::decode(reader)?;
                let prompt_id = Wire::decode(reader)?;
                let accept = Wire::decode(reader)?;
                Self::AnswerExtensionPermission {
                    request_id,
                    prompt_id,
                    accept,
                }
            }
            49 => {
                let request_id = Wire::decode(reader)?;
                let extension_id = Wire::decode(reader)?;
                let enabled = Wire::decode(reader)?;
                Self::ExtensionSetEnabled {
                    request_id,
                    extension_id,
                    enabled,
                }
            }
            50 => {
                let request_id = Wire::decode(reader)?;
                let extension_id = Wire::decode(reader)?;
                Self::ExtensionRemove {
                    request_id,
                    extension_id,
                }
            }
            51 => {
                let request_id = Wire::decode(reader)?;
                let extension_id = Wire::decode(reader)?;
                let allowed = Wire::decode(reader)?;
                Self::ExtensionSetPrivateAllowed {
                    request_id,
                    extension_id,
                    allowed,
                }
            }
            52 => {
                let request_id = Wire::decode(reader)?;
                let extension_id = Wire::decode(reader)?;
                let pinned = Wire::decode(reader)?;
                Self::ExtensionSetPinned {
                    request_id,
                    extension_id,
                    pinned,
                }
            }
            53 => {
                let request_id = Wire::decode(reader)?;
                let enabled = Wire::decode(reader)?;
                Self::ExtensionSetAllowUnsigned {
                    request_id,
                    enabled,
                }
            }
            54 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                let extension_id = Wire::decode(reader)?;
                Self::ExtensionClickAction {
                    request_id,
                    view_id,
                    extension_id,
                }
            }
            55 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                let extension_id = Wire::decode(reader)?;
                Self::ExtensionOpenOptions {
                    request_id,
                    view_id,
                    extension_id,
                }
            }
            56 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                let extension_id = Wire::decode(reader)?;
                Self::ExtensionToggleSidebar {
                    request_id,
                    view_id,
                    extension_id,
                }
            }
            57 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                let shortcut = Wire::decode(reader)?;
                Self::ExtensionDispatchShortcut {
                    request_id,
                    view_id,
                    shortcut,
                }
            }
            58 => {
                let request_id = Wire::decode(reader)?;
                let shortcuts_json = Wire::decode(reader)?;
                Self::ExtensionReserveShortcuts {
                    request_id,
                    shortcuts_json,
                }
            }
            59 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                Self::ExtensionClosePopup {
                    request_id,
                    view_id,
                }
            }
            60 => {
                let request_id = Wire::decode(reader)?;
                let json = Wire::decode(reader)?;
                Self::ExtensionWindowReport { request_id, json }
            }
            61 => {
                let request_id = Wire::decode(reader)?;
                let window_request_id = Wire::decode(reader)?;
                let error = Wire::decode(reader)?;
                let window_key = Wire::decode(reader)?;
                let has_window_key = Wire::decode(reader)?;
                Self::ExtensionWindowRequestDone {
                    request_id,
                    window_request_id,
                    error,
                    window_key,
                    has_window_key,
                }
            }
            62 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                Self::HardReload {
                    request_id,
                    view_id,
                }
            }
            63 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                let zoom = Wire::decode(reader)?;
                Self::SetZoom {
                    request_id,
                    view_id,
                    zoom,
                }
            }
            64 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                let muted = Wire::decode(reader)?;
                Self::SetMuted {
                    request_id,
                    view_id,
                    muted,
                }
            }
            65 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                let volume = Wire::decode(reader)?;
                Self::SetVolume {
                    request_id,
                    view_id,
                    volume,
                }
            }
            66 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                let action = Wire::decode(reader)?;
                Self::MediaCommand {
                    request_id,
                    view_id,
                    action,
                }
            }
            67 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                let keep_playing = Wire::decode(reader)?;
                Self::CloseVideoWindow {
                    request_id,
                    view_id,
                    keep_playing,
                }
            }
            68 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                Self::ExitFullscreen {
                    request_id,
                    view_id,
                }
            }
            69 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                let area = Wire::decode(reader)?;
                let rect = Wire::decode(reader)?;
                Self::Screenshot {
                    request_id,
                    view_id,
                    area,
                    rect,
                }
            }
            70 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                let width = Wire::decode(reader)?;
                let height = Wire::decode(reader)?;
                Self::Thumbnail {
                    request_id,
                    view_id,
                    width,
                    height,
                }
            }
            71 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                let options = Wire::decode(reader)?;
                Self::PrintToPdf {
                    request_id,
                    view_id,
                    options,
                }
            }
            72 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                Self::GetPageSource {
                    request_id,
                    view_id,
                }
            }
            73 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                let source = Wire::decode(reader)?;
                Self::RunScript {
                    request_id,
                    view_id,
                    source,
                }
            }
            74 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                Self::GetViewHistory {
                    request_id,
                    view_id,
                }
            }
            75 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                Self::SnapshotView {
                    request_id,
                    view_id,
                }
            }
            76 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                let id = Wire::decode(reader)?;
                Self::AnswerSelect {
                    request_id,
                    view_id,
                    id,
                }
            }
            77 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                let color = Wire::decode(reader)?;
                let done = Wire::decode(reader)?;
                Self::AnswerColor {
                    request_id,
                    view_id,
                    color,
                    done,
                }
            }
            78 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                let value = Wire::decode(reader)?;
                Self::AnswerDate {
                    request_id,
                    view_id,
                    value,
                }
            }
            79 => {
                let request_id = Wire::decode(reader)?;
                let notification_id = Wire::decode(reader)?;
                Self::ClickNotification {
                    request_id,
                    notification_id,
                }
            }
            80 => {
                let request_id = Wire::decode(reader)?;
                let notification_id = Wire::decode(reader)?;
                Self::CloseNotification {
                    request_id,
                    notification_id,
                }
            }
            81 => {
                let request_id = Wire::decode(reader)?;
                let location = Wire::decode(reader)?;
                Self::SetLocation {
                    request_id,
                    location,
                }
            }
            82 => {
                let request_id = Wire::decode(reader)?;
                let preferences = Wire::decode(reader)?;
                Self::SetPreferences {
                    request_id,
                    preferences,
                }
            }
            83 => {
                let request_id = Wire::decode(reader)?;
                let proxy = Wire::decode(reader)?;
                Self::SetProxy { request_id, proxy }
            }
            84 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                Self::GetSiteInfo {
                    request_id,
                    view_id,
                }
            }
            85 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                let origin = Wire::decode(reader)?;
                let permission = Wire::decode(reader)?;
                let setting = Wire::decode(reader)?;
                Self::SetSitePermission {
                    request_id,
                    view_id,
                    origin,
                    permission,
                    setting,
                }
            }
            86 => {
                let request_id = Wire::decode(reader)?;
                Self::ListSiteData { request_id }
            }
            87 => {
                let request_id = Wire::decode(reader)?;
                let site = Wire::decode(reader)?;
                Self::ClearSite { request_id, site }
            }
            88 => {
                let request_id = Wire::decode(reader)?;
                let options = Wire::decode(reader)?;
                Self::ClearData {
                    request_id,
                    options,
                }
            }
            89 => {
                let request_id = Wire::decode(reader)?;
                let list = Wire::decode(reader)?;
                Self::SetBlockList { request_id, list }
            }
            90 => {
                let request_id = Wire::decode(reader)?;
                let id = Wire::decode(reader)?;
                Self::RemoveBlockList { request_id, id }
            }
            91 => {
                let request_id = Wire::decode(reader)?;
                let rules = Wire::decode(reader)?;
                Self::SetBlockRules { request_id, rules }
            }
            92 => {
                let request_id = Wire::decode(reader)?;
                let site = Wire::decode(reader)?;
                let enabled = Wire::decode(reader)?;
                Self::SetBlockingForSite {
                    request_id,
                    site,
                    enabled,
                }
            }
            93 => {
                let request_id = Wire::decode(reader)?;
                let url = Wire::decode(reader)?;
                let max_bytes = Wire::decode(reader)?;
                Self::Fetch {
                    request_id,
                    url,
                    max_bytes,
                }
            }
            94 => {
                let request_id = Wire::decode(reader)?;
                let url = Wire::decode(reader)?;
                let max_bytes = Wire::decode(reader)?;
                let path = Wire::decode(reader)?;
                Self::FetchFile {
                    request_id,
                    url,
                    max_bytes,
                    path,
                }
            }
            95 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                let document = Wire::decode(reader)?;
                let origin = Wire::decode(reader)?;
                let username = Wire::decode(reader)?;
                let password = Wire::decode(reader)?;
                Self::FillLogin {
                    request_id,
                    view_id,
                    document,
                    origin,
                    username,
                    password,
                }
            }
            96 => {
                let request_id = Wire::decode(reader)?;
                Self::GetProcesses { request_id }
            }
            97 => {
                let request_id = Wire::decode(reader)?;
                let pid = Wire::decode(reader)?;
                Self::EndProcess { request_id, pid }
            }
            98 => {
                let request_id = Wire::decode(reader)?;
                let enabled = Wire::decode(reader)?;
                Self::SetDevTools {
                    request_id,
                    enabled,
                }
            }
            tag => {
                return Err(DecodeError::UnknownTag {
                    what: "EngineCommand",
                    tag: tag.into(),
                });
            }
        })
    }
}

#[derive(Debug)]
pub enum EngineEvent {
    /// The one answer to a command.
    Reply {
        request_id: RequestId,
        reply: Result<EngineReply, EngineError>,
    },
    LoadStarted {
        view_id: ViewId,
        url: String,
    },
    UrlChanged {
        view_id: ViewId,
        url: String,
    },
    TitleChanged {
        view_id: ViewId,
        title: String,
    },
    LoadProgress {
        view_id: ViewId,
        progress: f32,
    },
    HistoryChanged {
        view_id: ViewId,
        can_go_back: bool,
        can_go_forward: bool,
        /// Index of the current entry.
        position: u32,
        /// Number of entries.
        length: u32,
    },
    LoadFinished {
        view_id: ViewId,
        url: String,
    },
    LoadFailed {
        view_id: ViewId,
        url: String,
        message: String,
    },
    FrameReady {
        view_id: ViewId,
        frame_id: FrameId,
        frame: FrameData,
    },
    Crashed {
        view_id: ViewId,
        reason: String,
    },
    PopupRequested {
        popup_id: RequestId,
        opener: Option<ViewId>,
        url: String,
        activate: bool,
        is_popup: bool,
        /// The browser or an extension opens it, not a page, so nothing blocks it.
        trusted: bool,
    },
    /// An extension asked to show this tab.
    TabActivationRequested {
        view_id: ViewId,
    },
    /// A page asked for a small window with its video, which is a view of its own.
    /// Show it right away; `ViewClosed` tells when the window has to go.
    VideoWindowOpened {
        view_id: ViewId,
        video: ViewId,
        width: u32,
        height: u32,
    },
    /// The video changed its shape. The size is a wish, in points.
    VideoWindowResized {
        view_id: ViewId,
        width: u32,
        height: u32,
    },
    ViewClosed {
        view_id: ViewId,
    },
    CursorChanged {
        view_id: ViewId,
        cursor: CursorShape,
    },
    InputMethodStateChanged {
        view_id: ViewId,
        state: InputMethodState,
    },
    ClipboardChanged {
        view_id: ViewId,
        text: String,
    },
    DialogRequested {
        dialog_id: RequestId,
        view_id: ViewId,
        kind: DialogKind,
        message: String,
        default_text: String,
    },
    ClipboardReadRequested {
        read_id: ClipboardReadId,
        view_id: ViewId,
    },
    FindInPageResult {
        view_id: ViewId,
        current_match: u32,
        total_matches: Option<u32>,
    },
    ZoomChanged {
        view_id: ViewId,
        zoom: f64,
    },
    ContextMenuRequested(ContextMenuRequested),
    PermissionRequested(PermissionRequest),
    PermissionCanceled {
        permission_id: PermissionId,
        view_id: ViewId,
    },
    AuthenticationRequested(AuthenticationRequest),
    AuthenticationCanceled {
        auth_id: AuthId,
        view_id: ViewId,
    },
    FilePickerRequested(FilePickerRequest),
    DownloadPathRequested {
        path_id: DownloadPathId,
        suggested_path: String,
    },
    DownloadChanged {
        change: DownloadChange,
        download: DownloadEntry,
    },
    HistoryListResult {
        request_id: RequestId,
        entries: Vec<HistoryEntry>,
    },
    AutocompleteResults {
        request_id: RequestId,
        entries: Vec<AutocompleteEntry>,
    },
    ExtensionsChanged {
        change: u32,
    },
    ExtensionsState {
        request_id: RequestId,
        json: String,
    },
    ExtensionInstallPrompt {
        prompt_id: u64,
        json: String,
    },
    ExtensionPermissionPrompt {
        prompt_id: u64,
        json: String,
    },
    ExtensionPermissionClosed {
        prompt_id: u64,
    },
    ExtensionNotice {
        title: String,
        text: String,
    },
    ExtensionWindowRequest {
        request_id: u64,
        json: String,
    },
    FaviconChanged {
        view_id: ViewId,
        /// PNG; empty when the page has none.
        png: Vec<u8>,
    },
    IndicatorsChanged {
        view_id: ViewId,
        indicators: Indicators,
    },
    MediaChanged(MediaInfo),
    /// The pointer is over a link, or left it.
    LinkHovered {
        view_id: ViewId,
        url: Option<String>,
    },
    TooltipChanged {
        view_id: ViewId,
        text: Option<String>,
    },
    /// `0xRRGGBB`.
    ThemeColorChanged {
        view_id: ViewId,
        color: Option<u32>,
    },
    FullscreenChanged {
        view_id: ViewId,
        fullscreen: bool,
    },
    SelectRequested(SelectRequest),
    ColorRequested {
        view_id: ViewId,
        color: u32,
    },
    DateRequested(DateRequest),
    /// The page closed its own select, color or date picker.
    PickerClosed {
        view_id: ViewId,
    },
    /// The page whose alert, question or "leave this page?" was open is gone.
    DialogWithdrawn {
        view_id: ViewId,
    },
    /// The page that asked for files is gone. An answer does nothing any more.
    FilePickerWithdrawn {
        view_id: ViewId,
    },
    /// The page asked to be printed, with `window.print()`. At most once a second.
    PrintRequested {
        view_id: ViewId,
    },
    NotificationShown(PageNotification),
    NotificationClosed {
        notification_id: u64,
    },
    /// A page that may know the position asks for it. One question at a time.
    LocationRequested,
    /// A page wants to open an address that belongs to another app.
    ExternalLinkRequested {
        view_id: ViewId,
        url: String,
    },
    LoginFieldFocused(LoginField),
    LoginFieldBlurred {
        view_id: ViewId,
    },
    /// Sent after a form with a password; it does not mean the login worked.
    LoginSubmitted(SubmittedLogin),
    /// Blocked on this page since it started loading.
    PageBlockedChanged {
        view_id: ViewId,
        total: u64,
        hosts: Vec<BlockedHost>,
    },
    /// Blocked in the whole browser since the last event.
    RequestsBlocked {
        count: u64,
        private: bool,
    },
    ScreenshotReady {
        request_id: RequestId,
        view_id: ViewId,
        width: u32,
        height: u32,
        png: Vec<u8>,
    },
    /// Opaque RGBA, 8 bits each, rows without padding.
    ThumbnailReady {
        request_id: RequestId,
        view_id: ViewId,
        width: u32,
        height: u32,
        rgba: Vec<u8>,
    },
    PageSource {
        request_id: RequestId,
        view_id: ViewId,
        url: String,
        source: String,
    },
    ScriptResult {
        request_id: RequestId,
        view_id: ViewId,
        /// The value as JSON.
        json: Option<String>,
        error: String,
    },
    ViewHistory {
        request_id: RequestId,
        view_id: ViewId,
        entries: Vec<HistoryStep>,
        position: u32,
    },
    ViewSnapshot {
        request_id: RequestId,
        view_id: ViewId,
        /// Empty when the page can't be brought back.
        state: Vec<u8>,
    },
    SiteInfoResult {
        request_id: RequestId,
        view_id: ViewId,
        info: SiteInfo,
    },
    SiteDataResult {
        request_id: RequestId,
        sites: Vec<SiteData>,
    },
    Fetched {
        request_id: RequestId,
        status: u32,
        bytes: Vec<u8>,
        error: String,
    },
    Processes {
        request_id: RequestId,
        processes: Vec<ProcessInfo>,
    },
    DevTools {
        request_id: RequestId,
        enabled: bool,
        port: u32,
    },
    /// The engine host received a process termination signal (SIGINT/SIGTERM).
    /// The host should shut the application down through its normal quit path.
    ShutdownRequested,
}

impl EngineEvent {
    /// The view this event is about; for a popup the view that opened it.
    pub fn view_id(&self) -> Option<ViewId> {
        match self {
            Self::ContextMenuRequested(value) => Some(value.view_id),
            Self::PermissionRequested(value) => Some(value.view_id),
            Self::AuthenticationRequested(value) => Some(value.view_id),
            Self::FilePickerRequested(value) => Some(value.view_id),
            Self::MediaChanged(value) => Some(value.view_id),
            Self::SelectRequested(value) => Some(value.view_id),
            Self::DateRequested(value) => Some(value.view_id),
            Self::NotificationShown(value) => value.view_id,
            Self::LoginFieldFocused(value) => Some(value.view_id),
            Self::LoginSubmitted(value) => Some(value.view_id),
            Self::LoadStarted { view_id, .. }
            | Self::UrlChanged { view_id, .. }
            | Self::TitleChanged { view_id, .. }
            | Self::LoadProgress { view_id, .. }
            | Self::HistoryChanged { view_id, .. }
            | Self::LoadFinished { view_id, .. }
            | Self::LoadFailed { view_id, .. }
            | Self::FrameReady { view_id, .. }
            | Self::Crashed { view_id, .. }
            | Self::TabActivationRequested { view_id, .. }
            | Self::VideoWindowOpened { view_id, .. }
            | Self::VideoWindowResized { view_id, .. }
            | Self::ViewClosed { view_id, .. }
            | Self::CursorChanged { view_id, .. }
            | Self::InputMethodStateChanged { view_id, .. }
            | Self::ClipboardChanged { view_id, .. }
            | Self::DialogRequested { view_id, .. }
            | Self::ClipboardReadRequested { view_id, .. }
            | Self::FindInPageResult { view_id, .. }
            | Self::ZoomChanged { view_id, .. }
            | Self::PermissionCanceled { view_id, .. }
            | Self::AuthenticationCanceled { view_id, .. }
            | Self::FaviconChanged { view_id, .. }
            | Self::IndicatorsChanged { view_id, .. }
            | Self::LinkHovered { view_id, .. }
            | Self::TooltipChanged { view_id, .. }
            | Self::ThemeColorChanged { view_id, .. }
            | Self::FullscreenChanged { view_id, .. }
            | Self::ColorRequested { view_id, .. }
            | Self::PickerClosed { view_id, .. }
            | Self::DialogWithdrawn { view_id, .. }
            | Self::FilePickerWithdrawn { view_id, .. }
            | Self::PrintRequested { view_id, .. }
            | Self::ExternalLinkRequested { view_id, .. }
            | Self::LoginFieldBlurred { view_id, .. }
            | Self::PageBlockedChanged { view_id, .. }
            | Self::ScreenshotReady { view_id, .. }
            | Self::ThumbnailReady { view_id, .. }
            | Self::PageSource { view_id, .. }
            | Self::ScriptResult { view_id, .. }
            | Self::ViewHistory { view_id, .. }
            | Self::ViewSnapshot { view_id, .. }
            | Self::SiteInfoResult { view_id, .. } => Some(*view_id),
            Self::PopupRequested { opener, .. } => *opener,
            _ => None,
        }
    }

    /// The command this event answers.
    pub fn request_id(&self) -> Option<RequestId> {
        match self {
            Self::Reply { request_id, .. }
            | Self::HistoryListResult { request_id, .. }
            | Self::AutocompleteResults { request_id, .. }
            | Self::ExtensionsState { request_id, .. }
            | Self::ScreenshotReady { request_id, .. }
            | Self::ThumbnailReady { request_id, .. }
            | Self::PageSource { request_id, .. }
            | Self::ScriptResult { request_id, .. }
            | Self::ViewHistory { request_id, .. }
            | Self::ViewSnapshot { request_id, .. }
            | Self::SiteInfoResult { request_id, .. }
            | Self::SiteDataResult { request_id, .. }
            | Self::Fetched { request_id, .. }
            | Self::Processes { request_id, .. }
            | Self::DevTools { request_id, .. } => Some(*request_id),
            _ => None,
        }
    }

    /// A copy, or `None` for an event that carries pixels or file descriptors.
    pub fn try_clone(&self) -> Option<Self> {
        Some(match self {
            Self::Reply { request_id, reply } => Self::Reply {
                request_id: request_id.clone(),
                reply: reply.clone(),
            },
            Self::LoadStarted { view_id, url } => Self::LoadStarted {
                view_id: view_id.clone(),
                url: url.clone(),
            },
            Self::UrlChanged { view_id, url } => Self::UrlChanged {
                view_id: view_id.clone(),
                url: url.clone(),
            },
            Self::TitleChanged { view_id, title } => Self::TitleChanged {
                view_id: view_id.clone(),
                title: title.clone(),
            },
            Self::LoadProgress { view_id, progress } => Self::LoadProgress {
                view_id: view_id.clone(),
                progress: progress.clone(),
            },
            Self::HistoryChanged {
                view_id,
                can_go_back,
                can_go_forward,
                position,
                length,
            } => Self::HistoryChanged {
                view_id: view_id.clone(),
                can_go_back: can_go_back.clone(),
                can_go_forward: can_go_forward.clone(),
                position: position.clone(),
                length: length.clone(),
            },
            Self::LoadFinished { view_id, url } => Self::LoadFinished {
                view_id: view_id.clone(),
                url: url.clone(),
            },
            Self::LoadFailed {
                view_id,
                url,
                message,
            } => Self::LoadFailed {
                view_id: view_id.clone(),
                url: url.clone(),
                message: message.clone(),
            },
            Self::FrameReady { .. } => return None,
            Self::Crashed { view_id, reason } => Self::Crashed {
                view_id: view_id.clone(),
                reason: reason.clone(),
            },
            Self::PopupRequested {
                popup_id,
                opener,
                url,
                activate,
                is_popup,
                trusted,
            } => Self::PopupRequested {
                popup_id: popup_id.clone(),
                opener: opener.clone(),
                url: url.clone(),
                activate: activate.clone(),
                is_popup: is_popup.clone(),
                trusted: trusted.clone(),
            },
            Self::TabActivationRequested { view_id } => Self::TabActivationRequested {
                view_id: view_id.clone(),
            },
            Self::VideoWindowOpened {
                view_id,
                video,
                width,
                height,
            } => Self::VideoWindowOpened {
                view_id: view_id.clone(),
                video: video.clone(),
                width: width.clone(),
                height: height.clone(),
            },
            Self::VideoWindowResized {
                view_id,
                width,
                height,
            } => Self::VideoWindowResized {
                view_id: view_id.clone(),
                width: width.clone(),
                height: height.clone(),
            },
            Self::ViewClosed { view_id } => Self::ViewClosed {
                view_id: view_id.clone(),
            },
            Self::CursorChanged { view_id, cursor } => Self::CursorChanged {
                view_id: view_id.clone(),
                cursor: cursor.clone(),
            },
            Self::InputMethodStateChanged { view_id, state } => Self::InputMethodStateChanged {
                view_id: view_id.clone(),
                state: state.clone(),
            },
            Self::ClipboardChanged { view_id, text } => Self::ClipboardChanged {
                view_id: view_id.clone(),
                text: text.clone(),
            },
            Self::DialogRequested {
                dialog_id,
                view_id,
                kind,
                message,
                default_text,
            } => Self::DialogRequested {
                dialog_id: dialog_id.clone(),
                view_id: view_id.clone(),
                kind: kind.clone(),
                message: message.clone(),
                default_text: default_text.clone(),
            },
            Self::ClipboardReadRequested { read_id, view_id } => Self::ClipboardReadRequested {
                read_id: read_id.clone(),
                view_id: view_id.clone(),
            },
            Self::FindInPageResult {
                view_id,
                current_match,
                total_matches,
            } => Self::FindInPageResult {
                view_id: view_id.clone(),
                current_match: current_match.clone(),
                total_matches: total_matches.clone(),
            },
            Self::ZoomChanged { view_id, zoom } => Self::ZoomChanged {
                view_id: view_id.clone(),
                zoom: zoom.clone(),
            },
            Self::ContextMenuRequested(value) => Self::ContextMenuRequested(value.clone()),
            Self::PermissionRequested(value) => Self::PermissionRequested(value.clone()),
            Self::PermissionCanceled {
                permission_id,
                view_id,
            } => Self::PermissionCanceled {
                permission_id: permission_id.clone(),
                view_id: view_id.clone(),
            },
            Self::AuthenticationRequested(value) => Self::AuthenticationRequested(value.clone()),
            Self::AuthenticationCanceled { auth_id, view_id } => Self::AuthenticationCanceled {
                auth_id: auth_id.clone(),
                view_id: view_id.clone(),
            },
            Self::FilePickerRequested(value) => Self::FilePickerRequested(value.clone()),
            Self::DownloadPathRequested {
                path_id,
                suggested_path,
            } => Self::DownloadPathRequested {
                path_id: path_id.clone(),
                suggested_path: suggested_path.clone(),
            },
            Self::DownloadChanged { change, download } => Self::DownloadChanged {
                change: change.clone(),
                download: download.clone(),
            },
            Self::HistoryListResult {
                request_id,
                entries,
            } => Self::HistoryListResult {
                request_id: request_id.clone(),
                entries: entries.clone(),
            },
            Self::AutocompleteResults {
                request_id,
                entries,
            } => Self::AutocompleteResults {
                request_id: request_id.clone(),
                entries: entries.clone(),
            },
            Self::ExtensionsChanged { change } => Self::ExtensionsChanged {
                change: change.clone(),
            },
            Self::ExtensionsState { request_id, json } => Self::ExtensionsState {
                request_id: request_id.clone(),
                json: json.clone(),
            },
            Self::ExtensionInstallPrompt { prompt_id, json } => Self::ExtensionInstallPrompt {
                prompt_id: prompt_id.clone(),
                json: json.clone(),
            },
            Self::ExtensionPermissionPrompt { prompt_id, json } => {
                Self::ExtensionPermissionPrompt {
                    prompt_id: prompt_id.clone(),
                    json: json.clone(),
                }
            }
            Self::ExtensionPermissionClosed { prompt_id } => Self::ExtensionPermissionClosed {
                prompt_id: prompt_id.clone(),
            },
            Self::ExtensionNotice { title, text } => Self::ExtensionNotice {
                title: title.clone(),
                text: text.clone(),
            },
            Self::ExtensionWindowRequest { request_id, json } => Self::ExtensionWindowRequest {
                request_id: request_id.clone(),
                json: json.clone(),
            },
            Self::FaviconChanged { view_id, png } => Self::FaviconChanged {
                view_id: view_id.clone(),
                png: png.clone(),
            },
            Self::IndicatorsChanged {
                view_id,
                indicators,
            } => Self::IndicatorsChanged {
                view_id: view_id.clone(),
                indicators: indicators.clone(),
            },
            Self::MediaChanged(value) => Self::MediaChanged(value.clone()),
            Self::LinkHovered { view_id, url } => Self::LinkHovered {
                view_id: view_id.clone(),
                url: url.clone(),
            },
            Self::TooltipChanged { view_id, text } => Self::TooltipChanged {
                view_id: view_id.clone(),
                text: text.clone(),
            },
            Self::ThemeColorChanged { view_id, color } => Self::ThemeColorChanged {
                view_id: view_id.clone(),
                color: color.clone(),
            },
            Self::FullscreenChanged {
                view_id,
                fullscreen,
            } => Self::FullscreenChanged {
                view_id: view_id.clone(),
                fullscreen: fullscreen.clone(),
            },
            Self::SelectRequested(value) => Self::SelectRequested(value.clone()),
            Self::ColorRequested { view_id, color } => Self::ColorRequested {
                view_id: view_id.clone(),
                color: color.clone(),
            },
            Self::DateRequested(value) => Self::DateRequested(value.clone()),
            Self::PickerClosed { view_id } => Self::PickerClosed {
                view_id: view_id.clone(),
            },
            Self::DialogWithdrawn { view_id } => Self::DialogWithdrawn {
                view_id: view_id.clone(),
            },
            Self::FilePickerWithdrawn { view_id } => Self::FilePickerWithdrawn {
                view_id: view_id.clone(),
            },
            Self::PrintRequested { view_id } => Self::PrintRequested {
                view_id: view_id.clone(),
            },
            Self::NotificationShown(value) => Self::NotificationShown(value.clone()),
            Self::NotificationClosed { notification_id } => Self::NotificationClosed {
                notification_id: notification_id.clone(),
            },
            Self::LocationRequested => Self::LocationRequested,
            Self::ExternalLinkRequested { view_id, url } => Self::ExternalLinkRequested {
                view_id: view_id.clone(),
                url: url.clone(),
            },
            Self::LoginFieldFocused(value) => Self::LoginFieldFocused(value.clone()),
            Self::LoginFieldBlurred { view_id } => Self::LoginFieldBlurred {
                view_id: view_id.clone(),
            },
            Self::LoginSubmitted(value) => Self::LoginSubmitted(value.clone()),
            Self::PageBlockedChanged {
                view_id,
                total,
                hosts,
            } => Self::PageBlockedChanged {
                view_id: view_id.clone(),
                total: total.clone(),
                hosts: hosts.clone(),
            },
            Self::RequestsBlocked { count, private } => Self::RequestsBlocked {
                count: count.clone(),
                private: private.clone(),
            },
            Self::ScreenshotReady {
                request_id,
                view_id,
                width,
                height,
                png,
            } => Self::ScreenshotReady {
                request_id: request_id.clone(),
                view_id: view_id.clone(),
                width: width.clone(),
                height: height.clone(),
                png: png.clone(),
            },
            Self::ThumbnailReady {
                request_id,
                view_id,
                width,
                height,
                rgba,
            } => Self::ThumbnailReady {
                request_id: request_id.clone(),
                view_id: view_id.clone(),
                width: width.clone(),
                height: height.clone(),
                rgba: rgba.clone(),
            },
            Self::PageSource {
                request_id,
                view_id,
                url,
                source,
            } => Self::PageSource {
                request_id: request_id.clone(),
                view_id: view_id.clone(),
                url: url.clone(),
                source: source.clone(),
            },
            Self::ScriptResult {
                request_id,
                view_id,
                json,
                error,
            } => Self::ScriptResult {
                request_id: request_id.clone(),
                view_id: view_id.clone(),
                json: json.clone(),
                error: error.clone(),
            },
            Self::ViewHistory {
                request_id,
                view_id,
                entries,
                position,
            } => Self::ViewHistory {
                request_id: request_id.clone(),
                view_id: view_id.clone(),
                entries: entries.clone(),
                position: position.clone(),
            },
            Self::ViewSnapshot {
                request_id,
                view_id,
                state,
            } => Self::ViewSnapshot {
                request_id: request_id.clone(),
                view_id: view_id.clone(),
                state: state.clone(),
            },
            Self::SiteInfoResult {
                request_id,
                view_id,
                info,
            } => Self::SiteInfoResult {
                request_id: request_id.clone(),
                view_id: view_id.clone(),
                info: info.clone(),
            },
            Self::SiteDataResult { request_id, sites } => Self::SiteDataResult {
                request_id: request_id.clone(),
                sites: sites.clone(),
            },
            Self::Fetched {
                request_id,
                status,
                bytes,
                error,
            } => Self::Fetched {
                request_id: request_id.clone(),
                status: status.clone(),
                bytes: bytes.clone(),
                error: error.clone(),
            },
            Self::Processes {
                request_id,
                processes,
            } => Self::Processes {
                request_id: request_id.clone(),
                processes: processes.clone(),
            },
            Self::DevTools {
                request_id,
                enabled,
                port,
            } => Self::DevTools {
                request_id: request_id.clone(),
                enabled: enabled.clone(),
                port: port.clone(),
            },
            Self::ShutdownRequested => Self::ShutdownRequested,
        })
    }

    /// Appends the wire form to `out`.
    pub fn encode(&self, out: &mut Vec<u8>) {
        match self {
            Self::Reply { request_id, reply } => {
                0u16.encode(out);
                request_id.encode(out);
                <Option<ViewId> as Default>::default().encode(out);
                <String as Default>::default().encode(out);
                reply.encode(out);
            }
            Self::LoadStarted { view_id, url } => {
                1u16.encode(out);
                view_id.encode(out);
                url.encode(out);
            }
            Self::UrlChanged { view_id, url } => {
                2u16.encode(out);
                view_id.encode(out);
                url.encode(out);
            }
            Self::TitleChanged { view_id, title } => {
                3u16.encode(out);
                view_id.encode(out);
                title.encode(out);
            }
            Self::LoadProgress { view_id, progress } => {
                4u16.encode(out);
                view_id.encode(out);
                progress.encode(out);
            }
            Self::HistoryChanged {
                view_id,
                can_go_back,
                can_go_forward,
                position,
                length,
            } => {
                5u16.encode(out);
                view_id.encode(out);
                can_go_back.encode(out);
                can_go_forward.encode(out);
                position.encode(out);
                length.encode(out);
            }
            Self::LoadFinished { view_id, url } => {
                6u16.encode(out);
                view_id.encode(out);
                url.encode(out);
            }
            Self::LoadFailed {
                view_id,
                url,
                message,
            } => {
                7u16.encode(out);
                view_id.encode(out);
                url.encode(out);
                message.encode(out);
            }
            Self::FrameReady {
                view_id,
                frame_id,
                frame,
            } => {
                8u16.encode(out);
                view_id.encode(out);
                frame_id.encode(out);
                frame.encode(out);
            }
            Self::Crashed { view_id, reason } => {
                9u16.encode(out);
                view_id.encode(out);
                reason.encode(out);
            }
            Self::PopupRequested {
                popup_id,
                opener,
                url,
                activate,
                is_popup,
                trusted,
            } => {
                10u16.encode(out);
                popup_id.encode(out);
                opener.encode(out);
                url.encode(out);
                activate.encode(out);
                is_popup.encode(out);
                trusted.encode(out);
            }
            Self::TabActivationRequested { view_id } => {
                11u16.encode(out);
                view_id.encode(out);
            }
            Self::VideoWindowOpened {
                view_id,
                video,
                width,
                height,
            } => {
                12u16.encode(out);
                view_id.encode(out);
                video.encode(out);
                width.encode(out);
                height.encode(out);
            }
            Self::VideoWindowResized {
                view_id,
                width,
                height,
            } => {
                13u16.encode(out);
                view_id.encode(out);
                width.encode(out);
                height.encode(out);
            }
            Self::ViewClosed { view_id } => {
                14u16.encode(out);
                view_id.encode(out);
            }
            Self::CursorChanged { view_id, cursor } => {
                15u16.encode(out);
                view_id.encode(out);
                cursor.encode(out);
            }
            Self::InputMethodStateChanged { view_id, state } => {
                16u16.encode(out);
                view_id.encode(out);
                state.encode(out);
            }
            Self::ClipboardChanged { view_id, text } => {
                17u16.encode(out);
                view_id.encode(out);
                text.encode(out);
            }
            Self::DialogRequested {
                dialog_id,
                view_id,
                kind,
                message,
                default_text,
            } => {
                18u16.encode(out);
                dialog_id.encode(out);
                view_id.encode(out);
                kind.encode(out);
                message.encode(out);
                default_text.encode(out);
            }
            Self::ClipboardReadRequested { read_id, view_id } => {
                19u16.encode(out);
                read_id.encode(out);
                view_id.encode(out);
            }
            Self::FindInPageResult {
                view_id,
                current_match,
                total_matches,
            } => {
                20u16.encode(out);
                view_id.encode(out);
                current_match.encode(out);
                total_matches.encode(out);
            }
            Self::ZoomChanged { view_id, zoom } => {
                21u16.encode(out);
                view_id.encode(out);
                zoom.encode(out);
            }
            Self::ContextMenuRequested(value) => {
                22u16.encode(out);
                value.encode(out);
            }
            Self::PermissionRequested(value) => {
                23u16.encode(out);
                value.encode(out);
            }
            Self::PermissionCanceled {
                permission_id,
                view_id,
            } => {
                24u16.encode(out);
                permission_id.encode(out);
                view_id.encode(out);
            }
            Self::AuthenticationRequested(value) => {
                25u16.encode(out);
                value.encode(out);
            }
            Self::AuthenticationCanceled { auth_id, view_id } => {
                26u16.encode(out);
                auth_id.encode(out);
                view_id.encode(out);
            }
            Self::FilePickerRequested(value) => {
                27u16.encode(out);
                value.encode(out);
            }
            Self::DownloadPathRequested {
                path_id,
                suggested_path,
            } => {
                28u16.encode(out);
                path_id.encode(out);
                suggested_path.encode(out);
            }
            Self::DownloadChanged { change, download } => {
                29u16.encode(out);
                change.encode(out);
                download.encode(out);
            }
            Self::HistoryListResult {
                request_id,
                entries,
            } => {
                30u16.encode(out);
                request_id.encode(out);
                entries.encode(out);
            }
            Self::AutocompleteResults {
                request_id,
                entries,
            } => {
                31u16.encode(out);
                request_id.encode(out);
                entries.encode(out);
            }
            Self::ExtensionsChanged { change } => {
                32u16.encode(out);
                change.encode(out);
            }
            Self::ExtensionsState { request_id, json } => {
                33u16.encode(out);
                request_id.encode(out);
                json.encode(out);
            }
            Self::ExtensionInstallPrompt { prompt_id, json } => {
                34u16.encode(out);
                prompt_id.encode(out);
                json.encode(out);
            }
            Self::ExtensionPermissionPrompt { prompt_id, json } => {
                35u16.encode(out);
                prompt_id.encode(out);
                json.encode(out);
            }
            Self::ExtensionPermissionClosed { prompt_id } => {
                36u16.encode(out);
                prompt_id.encode(out);
            }
            Self::ExtensionNotice { title, text } => {
                37u16.encode(out);
                title.encode(out);
                text.encode(out);
            }
            Self::ExtensionWindowRequest { request_id, json } => {
                38u16.encode(out);
                request_id.encode(out);
                json.encode(out);
            }
            Self::FaviconChanged { view_id, png } => {
                39u16.encode(out);
                view_id.encode(out);
                png.encode(out);
            }
            Self::IndicatorsChanged {
                view_id,
                indicators,
            } => {
                40u16.encode(out);
                view_id.encode(out);
                indicators.encode(out);
            }
            Self::MediaChanged(value) => {
                41u16.encode(out);
                value.encode(out);
            }
            Self::LinkHovered { view_id, url } => {
                42u16.encode(out);
                view_id.encode(out);
                url.encode(out);
            }
            Self::TooltipChanged { view_id, text } => {
                43u16.encode(out);
                view_id.encode(out);
                text.encode(out);
            }
            Self::ThemeColorChanged { view_id, color } => {
                44u16.encode(out);
                view_id.encode(out);
                color.encode(out);
            }
            Self::FullscreenChanged {
                view_id,
                fullscreen,
            } => {
                45u16.encode(out);
                view_id.encode(out);
                fullscreen.encode(out);
            }
            Self::SelectRequested(value) => {
                46u16.encode(out);
                value.encode(out);
            }
            Self::ColorRequested { view_id, color } => {
                47u16.encode(out);
                view_id.encode(out);
                color.encode(out);
            }
            Self::DateRequested(value) => {
                48u16.encode(out);
                value.encode(out);
            }
            Self::PickerClosed { view_id } => {
                49u16.encode(out);
                view_id.encode(out);
            }
            Self::DialogWithdrawn { view_id } => {
                50u16.encode(out);
                view_id.encode(out);
            }
            Self::FilePickerWithdrawn { view_id } => {
                51u16.encode(out);
                view_id.encode(out);
            }
            Self::PrintRequested { view_id } => {
                52u16.encode(out);
                view_id.encode(out);
            }
            Self::NotificationShown(value) => {
                53u16.encode(out);
                value.encode(out);
            }
            Self::NotificationClosed { notification_id } => {
                54u16.encode(out);
                notification_id.encode(out);
            }
            Self::LocationRequested => 55u16.encode(out),
            Self::ExternalLinkRequested { view_id, url } => {
                56u16.encode(out);
                view_id.encode(out);
                url.encode(out);
            }
            Self::LoginFieldFocused(value) => {
                57u16.encode(out);
                value.encode(out);
            }
            Self::LoginFieldBlurred { view_id } => {
                58u16.encode(out);
                view_id.encode(out);
            }
            Self::LoginSubmitted(value) => {
                59u16.encode(out);
                value.encode(out);
            }
            Self::PageBlockedChanged {
                view_id,
                total,
                hosts,
            } => {
                60u16.encode(out);
                view_id.encode(out);
                total.encode(out);
                hosts.encode(out);
            }
            Self::RequestsBlocked { count, private } => {
                61u16.encode(out);
                count.encode(out);
                private.encode(out);
            }
            Self::ScreenshotReady {
                request_id,
                view_id,
                width,
                height,
                png,
            } => {
                62u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
                width.encode(out);
                height.encode(out);
                png.encode(out);
            }
            Self::ThumbnailReady {
                request_id,
                view_id,
                width,
                height,
                rgba,
            } => {
                63u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
                width.encode(out);
                height.encode(out);
                rgba.encode(out);
            }
            Self::PageSource {
                request_id,
                view_id,
                url,
                source,
            } => {
                64u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
                url.encode(out);
                source.encode(out);
            }
            Self::ScriptResult {
                request_id,
                view_id,
                json,
                error,
            } => {
                65u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
                json.encode(out);
                error.encode(out);
            }
            Self::ViewHistory {
                request_id,
                view_id,
                entries,
                position,
            } => {
                66u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
                entries.encode(out);
                position.encode(out);
            }
            Self::ViewSnapshot {
                request_id,
                view_id,
                state,
            } => {
                67u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
                state.encode(out);
            }
            Self::SiteInfoResult {
                request_id,
                view_id,
                info,
            } => {
                68u16.encode(out);
                request_id.encode(out);
                view_id.encode(out);
                info.encode(out);
            }
            Self::SiteDataResult { request_id, sites } => {
                69u16.encode(out);
                request_id.encode(out);
                sites.encode(out);
            }
            Self::Fetched {
                request_id,
                status,
                bytes,
                error,
            } => {
                70u16.encode(out);
                request_id.encode(out);
                status.encode(out);
                bytes.encode(out);
                error.encode(out);
            }
            Self::Processes {
                request_id,
                processes,
            } => {
                71u16.encode(out);
                request_id.encode(out);
                processes.encode(out);
            }
            Self::DevTools {
                request_id,
                enabled,
                port,
            } => {
                72u16.encode(out);
                request_id.encode(out);
                enabled.encode(out);
                port.encode(out);
            }
            Self::ShutdownRequested => 73u16.encode(out),
        }
    }

    /// Reads one whole message.
    pub fn decode(message: &[u8]) -> Result<Self, DecodeError> {
        let mut reader = Reader::new(message);
        let value = Self::decode_from(&mut reader)?;
        reader.finish()?;
        Ok(value)
    }

    fn decode_from(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(match u16::decode(reader)? {
            0 => {
                let request_id = Wire::decode(reader)?;
                <Option<ViewId> as Wire>::skip(reader)?;
                <String as Wire>::skip(reader)?;
                let reply = Wire::decode(reader)?;
                Self::Reply { request_id, reply }
            }
            1 => {
                let view_id = Wire::decode(reader)?;
                let url = Wire::decode(reader)?;
                Self::LoadStarted { view_id, url }
            }
            2 => {
                let view_id = Wire::decode(reader)?;
                let url = Wire::decode(reader)?;
                Self::UrlChanged { view_id, url }
            }
            3 => {
                let view_id = Wire::decode(reader)?;
                let title = Wire::decode(reader)?;
                Self::TitleChanged { view_id, title }
            }
            4 => {
                let view_id = Wire::decode(reader)?;
                let progress = Wire::decode(reader)?;
                Self::LoadProgress { view_id, progress }
            }
            5 => {
                let view_id = Wire::decode(reader)?;
                let can_go_back = Wire::decode(reader)?;
                let can_go_forward = Wire::decode(reader)?;
                let position = Wire::decode(reader)?;
                let length = Wire::decode(reader)?;
                Self::HistoryChanged {
                    view_id,
                    can_go_back,
                    can_go_forward,
                    position,
                    length,
                }
            }
            6 => {
                let view_id = Wire::decode(reader)?;
                let url = Wire::decode(reader)?;
                Self::LoadFinished { view_id, url }
            }
            7 => {
                let view_id = Wire::decode(reader)?;
                let url = Wire::decode(reader)?;
                let message = Wire::decode(reader)?;
                Self::LoadFailed {
                    view_id,
                    url,
                    message,
                }
            }
            8 => {
                let view_id = Wire::decode(reader)?;
                let frame_id = Wire::decode(reader)?;
                let frame = Wire::decode(reader)?;
                Self::FrameReady {
                    view_id,
                    frame_id,
                    frame,
                }
            }
            9 => {
                let view_id = Wire::decode(reader)?;
                let reason = Wire::decode(reader)?;
                Self::Crashed { view_id, reason }
            }
            10 => {
                let popup_id = Wire::decode(reader)?;
                let opener = Wire::decode(reader)?;
                let url = Wire::decode(reader)?;
                let activate = Wire::decode(reader)?;
                let is_popup = Wire::decode(reader)?;
                let trusted = Wire::decode(reader)?;
                Self::PopupRequested {
                    popup_id,
                    opener,
                    url,
                    activate,
                    is_popup,
                    trusted,
                }
            }
            11 => {
                let view_id = Wire::decode(reader)?;
                Self::TabActivationRequested { view_id }
            }
            12 => {
                let view_id = Wire::decode(reader)?;
                let video = Wire::decode(reader)?;
                let width = Wire::decode(reader)?;
                let height = Wire::decode(reader)?;
                Self::VideoWindowOpened {
                    view_id,
                    video,
                    width,
                    height,
                }
            }
            13 => {
                let view_id = Wire::decode(reader)?;
                let width = Wire::decode(reader)?;
                let height = Wire::decode(reader)?;
                Self::VideoWindowResized {
                    view_id,
                    width,
                    height,
                }
            }
            14 => {
                let view_id = Wire::decode(reader)?;
                Self::ViewClosed { view_id }
            }
            15 => {
                let view_id = Wire::decode(reader)?;
                let cursor = Wire::decode(reader)?;
                Self::CursorChanged { view_id, cursor }
            }
            16 => {
                let view_id = Wire::decode(reader)?;
                let state = Wire::decode(reader)?;
                Self::InputMethodStateChanged { view_id, state }
            }
            17 => {
                let view_id = Wire::decode(reader)?;
                let text = Wire::decode(reader)?;
                Self::ClipboardChanged { view_id, text }
            }
            18 => {
                let dialog_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                let kind = Wire::decode(reader)?;
                let message = Wire::decode(reader)?;
                let default_text = Wire::decode(reader)?;
                Self::DialogRequested {
                    dialog_id,
                    view_id,
                    kind,
                    message,
                    default_text,
                }
            }
            19 => {
                let read_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                Self::ClipboardReadRequested { read_id, view_id }
            }
            20 => {
                let view_id = Wire::decode(reader)?;
                let current_match = Wire::decode(reader)?;
                let total_matches = Wire::decode(reader)?;
                Self::FindInPageResult {
                    view_id,
                    current_match,
                    total_matches,
                }
            }
            21 => {
                let view_id = Wire::decode(reader)?;
                let zoom = Wire::decode(reader)?;
                Self::ZoomChanged { view_id, zoom }
            }
            22 => Self::ContextMenuRequested(Wire::decode(reader)?),
            23 => Self::PermissionRequested(Wire::decode(reader)?),
            24 => {
                let permission_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                Self::PermissionCanceled {
                    permission_id,
                    view_id,
                }
            }
            25 => Self::AuthenticationRequested(Wire::decode(reader)?),
            26 => {
                let auth_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                Self::AuthenticationCanceled { auth_id, view_id }
            }
            27 => Self::FilePickerRequested(Wire::decode(reader)?),
            28 => {
                let path_id = Wire::decode(reader)?;
                let suggested_path = Wire::decode(reader)?;
                Self::DownloadPathRequested {
                    path_id,
                    suggested_path,
                }
            }
            29 => {
                let change = Wire::decode(reader)?;
                let download = Wire::decode(reader)?;
                Self::DownloadChanged { change, download }
            }
            30 => {
                let request_id = Wire::decode(reader)?;
                let entries = Wire::decode(reader)?;
                Self::HistoryListResult {
                    request_id,
                    entries,
                }
            }
            31 => {
                let request_id = Wire::decode(reader)?;
                let entries = Wire::decode(reader)?;
                Self::AutocompleteResults {
                    request_id,
                    entries,
                }
            }
            32 => {
                let change = Wire::decode(reader)?;
                Self::ExtensionsChanged { change }
            }
            33 => {
                let request_id = Wire::decode(reader)?;
                let json = Wire::decode(reader)?;
                Self::ExtensionsState { request_id, json }
            }
            34 => {
                let prompt_id = Wire::decode(reader)?;
                let json = Wire::decode(reader)?;
                Self::ExtensionInstallPrompt { prompt_id, json }
            }
            35 => {
                let prompt_id = Wire::decode(reader)?;
                let json = Wire::decode(reader)?;
                Self::ExtensionPermissionPrompt { prompt_id, json }
            }
            36 => {
                let prompt_id = Wire::decode(reader)?;
                Self::ExtensionPermissionClosed { prompt_id }
            }
            37 => {
                let title = Wire::decode(reader)?;
                let text = Wire::decode(reader)?;
                Self::ExtensionNotice { title, text }
            }
            38 => {
                let request_id = Wire::decode(reader)?;
                let json = Wire::decode(reader)?;
                Self::ExtensionWindowRequest { request_id, json }
            }
            39 => {
                let view_id = Wire::decode(reader)?;
                let png = Wire::decode(reader)?;
                Self::FaviconChanged { view_id, png }
            }
            40 => {
                let view_id = Wire::decode(reader)?;
                let indicators = Wire::decode(reader)?;
                Self::IndicatorsChanged {
                    view_id,
                    indicators,
                }
            }
            41 => Self::MediaChanged(Wire::decode(reader)?),
            42 => {
                let view_id = Wire::decode(reader)?;
                let url = Wire::decode(reader)?;
                Self::LinkHovered { view_id, url }
            }
            43 => {
                let view_id = Wire::decode(reader)?;
                let text = Wire::decode(reader)?;
                Self::TooltipChanged { view_id, text }
            }
            44 => {
                let view_id = Wire::decode(reader)?;
                let color = Wire::decode(reader)?;
                Self::ThemeColorChanged { view_id, color }
            }
            45 => {
                let view_id = Wire::decode(reader)?;
                let fullscreen = Wire::decode(reader)?;
                Self::FullscreenChanged {
                    view_id,
                    fullscreen,
                }
            }
            46 => Self::SelectRequested(Wire::decode(reader)?),
            47 => {
                let view_id = Wire::decode(reader)?;
                let color = Wire::decode(reader)?;
                Self::ColorRequested { view_id, color }
            }
            48 => Self::DateRequested(Wire::decode(reader)?),
            49 => {
                let view_id = Wire::decode(reader)?;
                Self::PickerClosed { view_id }
            }
            50 => {
                let view_id = Wire::decode(reader)?;
                Self::DialogWithdrawn { view_id }
            }
            51 => {
                let view_id = Wire::decode(reader)?;
                Self::FilePickerWithdrawn { view_id }
            }
            52 => {
                let view_id = Wire::decode(reader)?;
                Self::PrintRequested { view_id }
            }
            53 => Self::NotificationShown(Wire::decode(reader)?),
            54 => {
                let notification_id = Wire::decode(reader)?;
                Self::NotificationClosed { notification_id }
            }
            55 => Self::LocationRequested,
            56 => {
                let view_id = Wire::decode(reader)?;
                let url = Wire::decode(reader)?;
                Self::ExternalLinkRequested { view_id, url }
            }
            57 => Self::LoginFieldFocused(Wire::decode(reader)?),
            58 => {
                let view_id = Wire::decode(reader)?;
                Self::LoginFieldBlurred { view_id }
            }
            59 => Self::LoginSubmitted(Wire::decode(reader)?),
            60 => {
                let view_id = Wire::decode(reader)?;
                let total = Wire::decode(reader)?;
                let hosts = Wire::decode(reader)?;
                Self::PageBlockedChanged {
                    view_id,
                    total,
                    hosts,
                }
            }
            61 => {
                let count = Wire::decode(reader)?;
                let private = Wire::decode(reader)?;
                Self::RequestsBlocked { count, private }
            }
            62 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                let width = Wire::decode(reader)?;
                let height = Wire::decode(reader)?;
                let png = Wire::decode(reader)?;
                Self::ScreenshotReady {
                    request_id,
                    view_id,
                    width,
                    height,
                    png,
                }
            }
            63 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                let width = Wire::decode(reader)?;
                let height = Wire::decode(reader)?;
                let rgba = Wire::decode(reader)?;
                Self::ThumbnailReady {
                    request_id,
                    view_id,
                    width,
                    height,
                    rgba,
                }
            }
            64 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                let url = Wire::decode(reader)?;
                let source = Wire::decode(reader)?;
                Self::PageSource {
                    request_id,
                    view_id,
                    url,
                    source,
                }
            }
            65 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                let json = Wire::decode(reader)?;
                let error = Wire::decode(reader)?;
                Self::ScriptResult {
                    request_id,
                    view_id,
                    json,
                    error,
                }
            }
            66 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                let entries = Wire::decode(reader)?;
                let position = Wire::decode(reader)?;
                Self::ViewHistory {
                    request_id,
                    view_id,
                    entries,
                    position,
                }
            }
            67 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                let state = Wire::decode(reader)?;
                Self::ViewSnapshot {
                    request_id,
                    view_id,
                    state,
                }
            }
            68 => {
                let request_id = Wire::decode(reader)?;
                let view_id = Wire::decode(reader)?;
                let info = Wire::decode(reader)?;
                Self::SiteInfoResult {
                    request_id,
                    view_id,
                    info,
                }
            }
            69 => {
                let request_id = Wire::decode(reader)?;
                let sites = Wire::decode(reader)?;
                Self::SiteDataResult { request_id, sites }
            }
            70 => {
                let request_id = Wire::decode(reader)?;
                let status = Wire::decode(reader)?;
                let bytes = Wire::decode(reader)?;
                let error = Wire::decode(reader)?;
                Self::Fetched {
                    request_id,
                    status,
                    bytes,
                    error,
                }
            }
            71 => {
                let request_id = Wire::decode(reader)?;
                let processes = Wire::decode(reader)?;
                Self::Processes {
                    request_id,
                    processes,
                }
            }
            72 => {
                let request_id = Wire::decode(reader)?;
                let enabled = Wire::decode(reader)?;
                let port = Wire::decode(reader)?;
                Self::DevTools {
                    request_id,
                    enabled,
                    port,
                }
            }
            73 => Self::ShutdownRequested,
            tag => {
                return Err(DecodeError::UnknownTag {
                    what: "EngineEvent",
                    tag: tag.into(),
                });
            }
        })
    }
}
