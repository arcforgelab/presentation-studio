//! Lossless protobuf envelope. Fields not explicitly edited retain their exact bytes.
use crate::{CompatError, Result};

const MAX_FIELDS: usize = 1_000_000;
#[derive(Clone, Debug)]
pub struct Field {
    pub number: u32,
    pub kind: u8,
    pub raw: Vec<u8>,
    pub value: Vec<u8>,
    key_len: usize,
}
#[derive(Clone, Debug, Default)]
pub struct Message {
    pub fields: Vec<Field>,
}

fn varint(input: &[u8], at: &mut usize) -> Result<u64> {
    let mut out = 0u64;
    for n in 0..10 {
        let byte = *input
            .get(*at)
            .ok_or_else(|| CompatError::Malformed("truncated varint".into()))?;
        *at += 1;
        if n == 9 && byte > 1 {
            return Err(CompatError::Malformed("varint overflow".into()));
        }
        out |= ((byte & 127) as u64) << (n * 7);
        if byte & 128 == 0 {
            return Ok(out);
        }
    }
    Err(CompatError::Malformed("varint overflow".into()))
}
fn put_varint(mut value: u64, out: &mut Vec<u8>) {
    while value >= 128 {
        out.push(value as u8 | 128);
        value >>= 7;
    }
    out.push(value as u8);
}
fn skip_group(input: &[u8], at: &mut usize, number: u32, depth: usize) -> Result<()> {
    if depth > 64 {
        return Err(CompatError::Malformed("protobuf nesting limit".into()));
    }
    loop {
        let key = varint(input, at)?;
        let field = (key >> 3) as u32;
        if key >> 3 == 0 || key >> 3 > 0x1fffffff {
            return Err(CompatError::Malformed("invalid field number".into()));
        }
        let kind = (key & 7) as u8;
        if kind == 4 {
            return if field == number {
                Ok(())
            } else {
                Err(CompatError::Malformed("mismatched group".into()))
            };
        }
        skip_value(input, at, kind, field, depth + 1)?;
    }
}
fn skip_value(input: &[u8], at: &mut usize, kind: u8, number: u32, depth: usize) -> Result<()> {
    let length = match kind {
        0 => {
            varint(input, at)?;
            0
        }
        1 => 8,
        2 => usize::try_from(varint(input, at)?)
            .map_err(|_| CompatError::Malformed("length overflow".into()))?,
        3 => {
            skip_group(input, at, number, depth)?;
            0
        }
        5 => 4,
        _ => return Err(CompatError::Malformed("invalid wire type".into())),
    };
    *at = at
        .checked_add(length)
        .filter(|end| *end <= input.len())
        .ok_or_else(|| CompatError::Malformed("truncated field".into()))?;
    Ok(())
}
impl Message {
    pub fn parse(input: &[u8]) -> Result<Self> {
        let mut fields = Vec::new();
        let mut at = 0;
        while at < input.len() {
            if fields.len() == MAX_FIELDS {
                return Err(CompatError::Malformed("field count limit".into()));
            }
            let start = at;
            let key = varint(input, &mut at)?;
            let key_len = at - start;
            if key >> 3 == 0 || key >> 3 > 0x1fffffff {
                return Err(CompatError::Malformed("invalid field number".into()));
            }
            let number = (key >> 3) as u32;
            let kind = (key & 7) as u8;
            let value_start = if kind == 2 {
                let mut i = at;
                varint(input, &mut i)?;
                i
            } else {
                at
            };
            skip_value(input, &mut at, kind, number, 0)?;
            fields.push(Field {
                number,
                kind,
                raw: input[start..at].to_vec(),
                value: input[value_start..at].to_vec(),
                key_len,
            });
        }
        Ok(Self { fields })
    }
    pub fn encode(&self) -> Vec<u8> {
        self.fields
            .iter()
            .flat_map(|f| f.raw.iter().copied())
            .collect()
    }
    pub fn all(&self, number: u32) -> impl Iterator<Item = &Field> {
        self.fields.iter().filter(move |f| f.number == number)
    }
    pub fn field(&self, number: u32) -> Option<&Field> {
        self.fields.iter().rev().find(|f| f.number == number)
    }
    pub fn text(&self, number: u32) -> String {
        self.field(number)
            .filter(|f| f.kind == 2)
            .and_then(|f| String::from_utf8(f.value.clone()).ok())
            .unwrap_or_default()
    }
    pub fn child(&self, number: u32) -> Result<Self> {
        let mut found = self.all(number);
        let first = found.next();
        if found.next().is_some() {
            return Err(CompatError::Unsupported(format!(
                "merged duplicate message field {number}"
            )));
        }
        match first {
            None => Ok(Self::default()),
            Some(f) if f.kind == 2 => Self::parse(&f.value),
            _ => Err(CompatError::Malformed("expected nested message".into())),
        }
    }
    pub fn double(&self, number: u32, default: f64) -> f64 {
        self.field(number)
            .filter(|f| f.kind == 1)
            .and_then(|f| f.value.as_slice().try_into().ok())
            .map(f64::from_le_bytes)
            .unwrap_or(default)
    }
    pub fn float(&self, number: u32, default: f32) -> f32 {
        self.field(number)
            .filter(|f| f.kind == 5)
            .and_then(|f| f.value.as_slice().try_into().ok())
            .map(f32::from_le_bytes)
            .unwrap_or(default)
    }
    pub fn uint(&self, number: u32) -> u64 {
        self.field(number)
            .filter(|f| f.kind == 0)
            .and_then(|f| varint(&f.value, &mut 0).ok())
            .unwrap_or(0)
    }
    pub fn set(&mut self, number: u32, kind: u8, value: Vec<u8>) {
        if let Some(field) = self.fields.iter_mut().rev().find(|f| f.number == number) {
            if field.kind == kind && field.value == value {
                return;
            }
            let mut raw = if field.kind == kind {
                field.raw[..field.key_len].to_vec()
            } else {
                let mut k = Vec::new();
                put_varint((number as u64) << 3 | kind as u64, &mut k);
                k
            };
            let key_len = raw.len();
            if kind == 2 {
                put_varint(value.len() as u64, &mut raw);
            }
            raw.extend(&value);
            *field = Field {
                number,
                kind,
                raw,
                value,
                key_len,
            };
        } else {
            self.push(number, kind, value);
        }
    }
    pub fn push(&mut self, number: u32, kind: u8, value: Vec<u8>) {
        let mut raw = vec![];
        put_varint((number as u64) << 3 | kind as u64, &mut raw);
        let key_len = raw.len();
        if kind == 2 {
            put_varint(value.len() as u64, &mut raw);
        }
        raw.extend(&value);
        self.fields.push(Field {
            number,
            kind,
            raw,
            value,
            key_len,
        });
    }
    pub fn clear(&mut self, number: u32) {
        self.fields.retain(|f| f.number != number);
    }
    pub fn set_text(&mut self, n: u32, text: &str) {
        self.set(n, 2, text.as_bytes().to_vec());
    }
    pub fn set_child(&mut self, n: u32, m: &Self) {
        self.set(n, 2, m.encode());
    }
    pub fn set_double(&mut self, n: u32, v: f64) {
        self.set(n, 1, v.to_le_bytes().to_vec());
    }
    pub fn set_float(&mut self, n: u32, v: f32) {
        self.set(n, 5, v.to_le_bytes().to_vec());
    }
    pub fn set_uint(&mut self, n: u32, v: u64) {
        let mut bytes = vec![];
        put_varint(v, &mut bytes);
        self.set(n, 0, bytes);
    }
    /// Update just one repeated child, retaining all other repeated occurrences.
    pub fn replace_occurrence(&mut self, n: u32, index: usize, value: Vec<u8>) -> Result<()> {
        let field = self
            .fields
            .iter_mut()
            .filter(|f| f.number == n)
            .nth(index)
            .ok_or_else(|| CompatError::Malformed("missing repeated field".into()))?;
        field.replace_message(value)
    }
}
impl Field {
    pub(super) fn replace_message(&mut self, value: Vec<u8>) -> Result<()> {
        if self.kind != 2 {
            return Err(CompatError::Malformed("expected message".into()));
        }
        if self.value != value {
            let mut raw = self.raw[..self.key_len].to_vec();
            put_varint(value.len() as u64, &mut raw);
            raw.extend(&value);
            self.raw = raw;
            self.value = value;
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn retains_noncanonical_varints_and_groups() {
        let raw = [
            0x88, 0x00, 0x81, 0x00, 0x93, 0x03, 0x08, 0x01, 0x94, 0x03, 0x12, 0x02, 0xff, 0xff,
        ];
        let mut m = Message::parse(&raw).unwrap();
        assert_eq!(m.encode(), raw);
        m.set_text(2, "ok");
        assert_eq!(&m.encode()[..10], &raw[..10]);
    }
    #[test]
    fn malformed_is_rejected() {
        for raw in [
            &[0u8][..],
            &[0x0a, 0xff][..],
            &[0x0d, 1][..],
            &[0x0b, 0x14][..],
            &[0xff; 11][..],
        ] {
            assert!(Message::parse(raw).is_err());
        }
    }
}
