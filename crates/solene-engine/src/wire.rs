//! The byte format under `protocol.rs`: little endian, no padding, lengths and
//! counts as `u32`, choices as a tag. bridge/src/wire.h is the C++ twin.

use solene_core::{
    AuthId, ClipboardReadId, DownloadPathId, FilePickerId, FrameId, PermissionId, RequestId, ViewId,
};
use std::fmt;

/// Longest list a decoder accepts. `bytes` and `str` are only bound by the message.
pub const MAX_LIST_LEN: usize = 10_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecodeError {
    /// The message ends inside a value, or a length points past its end.
    Truncated,
    TrailingBytes(usize),
    UnknownTag {
        what: &'static str,
        tag: u32,
    },
    ListTooLong(usize),
    InvalidUtf8,
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => write!(f, "message is cut off"),
            Self::TrailingBytes(count) => write!(f, "{count} bytes left over"),
            Self::UnknownTag { what, tag } => write!(f, "unknown {what} {tag}"),
            Self::ListTooLong(count) => write!(f, "list of {count} is too long"),
            Self::InvalidUtf8 => write!(f, "text is not UTF-8"),
        }
    }
}

impl std::error::Error for DecodeError {}

pub struct Reader<'a> {
    rest: &'a [u8],
}

impl<'a> Reader<'a> {
    pub fn new(message: &'a [u8]) -> Self {
        Self { rest: message }
    }

    pub fn take(&mut self, count: usize) -> Result<&'a [u8], DecodeError> {
        let (taken, rest) = self
            .rest
            .split_at_checked(count)
            .ok_or(DecodeError::Truncated)?;
        self.rest = rest;
        Ok(taken)
    }

    pub fn finish(self) -> Result<(), DecodeError> {
        match self.rest.len() {
            0 => Ok(()),
            count => Err(DecodeError::TrailingBytes(count)),
        }
    }

    fn length(&mut self) -> Result<usize, DecodeError> {
        u32::decode(self).map(|length| length as usize)
    }
}

fn encode_length(length: usize, out: &mut Vec<u8>) {
    // A message of 4 GiB does not fit the format; the decoder rejects the clamped length.
    u32::try_from(length).unwrap_or(u32::MAX).encode(out);
}

/// A value with a wire form.
pub trait Wire: Sized {
    /// Fewest bytes a value takes; bounds how many list items a message can hold.
    const MIN_SIZE: usize;

    fn encode(&self, out: &mut Vec<u8>);

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError>;

    fn skip(reader: &mut Reader<'_>) -> Result<(), DecodeError> {
        Self::decode(reader).map(drop)
    }

    fn encode_items(items: &[Self], out: &mut Vec<u8>) {
        for item in items {
            item.encode(out);
        }
    }

    fn decode_items(count: usize, reader: &mut Reader<'_>) -> Result<Vec<Self>, DecodeError> {
        if count > MAX_LIST_LEN {
            return Err(DecodeError::ListTooLong(count));
        }
        if count * Self::MIN_SIZE > reader.rest.len() {
            return Err(DecodeError::Truncated);
        }
        let mut items = Vec::with_capacity(count);
        for _ in 0..count {
            items.push(Self::decode(reader)?);
        }
        Ok(items)
    }
}

macro_rules! wire_number {
    ($($number:ty),*) => {$(
        impl Wire for $number {
            const MIN_SIZE: usize = size_of::<$number>();

            fn encode(&self, out: &mut Vec<u8>) {
                out.extend_from_slice(&self.to_le_bytes());
            }

            fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
                let bytes = reader.take(size_of::<$number>())?;
                Ok(Self::from_le_bytes(bytes.try_into().map_err(|_| DecodeError::Truncated)?))
            }
        }
    )*};
}
wire_number!(u16, u32, i32, u64, i64, f32, f64);

macro_rules! wire_id {
    ($($id:ty),*) => {$(
        impl Wire for $id {
            const MIN_SIZE: usize = 8;

            fn encode(&self, out: &mut Vec<u8>) {
                self.get().encode(out);
            }

            fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
                u64::decode(reader).map(Self::new)
            }
        }
    )*};
}
wire_id!(
    AuthId,
    ClipboardReadId,
    DownloadPathId,
    FilePickerId,
    FrameId,
    PermissionId,
    RequestId,
    ViewId
);

impl Wire for u8 {
    const MIN_SIZE: usize = 1;

    fn encode(&self, out: &mut Vec<u8>) {
        out.push(*self);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        reader.take(1).map(|bytes| bytes[0])
    }

    fn encode_items(items: &[Self], out: &mut Vec<u8>) {
        out.extend_from_slice(items);
    }

    fn decode_items(count: usize, reader: &mut Reader<'_>) -> Result<Vec<Self>, DecodeError> {
        reader.take(count).map(<[u8]>::to_vec)
    }
}

impl Wire for bool {
    const MIN_SIZE: usize = 1;

    fn encode(&self, out: &mut Vec<u8>) {
        out.push(u8::from(*self));
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        match u8::decode(reader)? {
            0 => Ok(false),
            1 => Ok(true),
            tag => Err(DecodeError::UnknownTag {
                what: "bool",
                tag: tag.into(),
            }),
        }
    }
}

impl Wire for String {
    const MIN_SIZE: usize = 4;

    fn encode(&self, out: &mut Vec<u8>) {
        encode_length(self.len(), out);
        out.extend_from_slice(self.as_bytes());
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let length = reader.length()?;
        let text = std::str::from_utf8(reader.take(length)?);
        text.map(str::to_owned)
            .map_err(|_| DecodeError::InvalidUtf8)
    }

    fn skip(reader: &mut Reader<'_>) -> Result<(), DecodeError> {
        let length = reader.length()?;
        reader.take(length).map(drop)
    }
}

impl<T: Wire> Wire for Vec<T> {
    const MIN_SIZE: usize = 4;

    fn encode(&self, out: &mut Vec<u8>) {
        encode_length(self.len(), out);
        T::encode_items(self, out);
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        let count = reader.length()?;
        T::decode_items(count, reader)
    }
}

impl<T: Wire> Wire for Option<T> {
    const MIN_SIZE: usize = 1;

    fn encode(&self, out: &mut Vec<u8>) {
        self.is_some().encode(out);
        if let Some(value) = self {
            value.encode(out);
        }
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        bool::decode(reader)?.then(|| T::decode(reader)).transpose()
    }
}

/// `true` and the value, or `false` and the error.
impl<T: Wire, E: Wire> Wire for Result<T, E> {
    const MIN_SIZE: usize = 1;

    fn encode(&self, out: &mut Vec<u8>) {
        self.is_ok().encode(out);
        match self {
            Ok(value) => value.encode(out),
            Err(error) => error.encode(out),
        }
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
        Ok(if bool::decode(reader)? {
            Ok(T::decode(reader)?)
        } else {
            Err(E::decode(reader)?)
        })
    }
}

macro_rules! wire_tuple {
    ($($name:ident $index:tt),+) => {
        impl<$($name: Wire),+> Wire for ($($name,)+) {
            const MIN_SIZE: usize = 0 $(+ $name::MIN_SIZE)+;

            fn encode(&self, out: &mut Vec<u8>) {
                $(self.$index.encode(out);)+
            }

            fn decode(reader: &mut Reader<'_>) -> Result<Self, DecodeError> {
                Ok(($($name::decode(reader)?,)+))
            }
        }
    };
}
wire_tuple!(A 0, B 1);
wire_tuple!(A 0, B 1, C 2);
wire_tuple!(A 0, B 1, C 2, D 3);
