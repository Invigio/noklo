//! Minimal schemaless protobuf reader: enough to walk Antigravity's blobs.

#[derive(Debug, Clone)]
pub enum Val<'a> {
    Int(u64),
    Bytes(&'a [u8]),
    Fixed,
}

#[derive(Debug, Clone)]
pub struct Field<'a> {
    pub num: u32,
    pub val: Val<'a>,
}

fn varint(buf: &[u8], pos: &mut usize) -> Option<u64> {
    let (mut result, mut shift) = (0u64, 0u32);
    loop {
        let b = *buf.get(*pos)?;
        *pos += 1;
        if shift < 64 {
            result |= u64::from(b & 0x7f) << shift;
        }
        shift += 7;
        if b & 0x80 == 0 {
            return Some(result);
        }
        if shift > 70 {
            return None;
        }
    }
}

/// Parses one message level. Returns None for anything malformed.
pub fn parse(buf: &[u8]) -> Option<Vec<Field<'_>>> {
    let mut out = Vec::new();
    let mut pos = 0;
    while pos < buf.len() {
        let key = varint(buf, &mut pos)?;
        let num = (key >> 3) as u32;
        if num == 0 {
            return None;
        }
        let val = match key & 7 {
            0 => Val::Int(varint(buf, &mut pos)?),
            1 => {
                pos += 8;
                Val::Fixed
            }
            5 => {
                pos += 4;
                Val::Fixed
            }
            2 => {
                let len = varint(buf, &mut pos)? as usize;
                let end = pos.checked_add(len)?;
                if end > buf.len() {
                    return None;
                }
                let v = &buf[pos..end];
                pos = end;
                Val::Bytes(v)
            }
            _ => return None,
        };
        if pos > buf.len() {
            return None;
        }
        out.push(Field { num, val });
    }
    Some(out)
}

pub fn int(fields: &[Field], num: u32) -> Option<u64> {
    fields.iter().find_map(|f| match f.val {
        Val::Int(v) if f.num == num => Some(v),
        _ => None,
    })
}

pub fn bytes<'a>(fields: &[Field<'a>], num: u32) -> Option<&'a [u8]> {
    fields.iter().find_map(|f| match f.val {
        Val::Bytes(v) if f.num == num => Some(v),
        _ => None,
    })
}

pub fn all_bytes<'a>(fields: &[Field<'a>], num: u32) -> Vec<&'a [u8]> {
    fields
        .iter()
        .filter_map(|f| match f.val {
            Val::Bytes(v) if f.num == num => Some(v),
            _ => None,
        })
        .collect()
}

pub fn string(fields: &[Field], num: u32) -> Option<String> {
    bytes(fields, num).and_then(|b| std::str::from_utf8(b).ok()).map(str::to_string)
}

#[cfg(test)]
pub mod enc {
    pub fn varint(mut v: u64) -> Vec<u8> {
        let mut out = Vec::new();
        loop {
            let mut b = (v & 0x7f) as u8;
            v >>= 7;
            if v != 0 {
                b |= 0x80;
            }
            out.push(b);
            if v == 0 {
                return out;
            }
        }
    }
    pub fn int(f: u32, v: u64) -> Vec<u8> {
        let mut o = varint(u64::from(f << 3));
        o.extend(varint(v));
        o
    }
    pub fn bytes(f: u32, b: &[u8]) -> Vec<u8> {
        let mut o = varint(u64::from((f << 3) | 2));
        o.extend(varint(b.len() as u64));
        o.extend_from_slice(b);
        o
    }
    pub fn msg(f: u32, parts: &[Vec<u8>]) -> Vec<u8> {
        bytes(f, &parts.concat())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_nested() {
        let buf = [enc::int(1, 300), enc::bytes(2, b"hi"), enc::msg(3, &[enc::int(1, 7)])].concat();
        let f = parse(&buf).unwrap();
        assert_eq!(int(&f, 1), Some(300));
        assert_eq!(string(&f, 2).as_deref(), Some("hi"));
        assert_eq!(int(&parse(bytes(&f, 3).unwrap()).unwrap(), 1), Some(7));
        assert!(parse(&[0x12, 0x05, 0x01]).is_none());
    }
}
