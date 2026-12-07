use super::outline::{Outline, Type2};

fn be<const N: usize>(bytes: &[u8], offset: usize) -> Option<[u8; N]> {
    bytes.get(offset..offset.checked_add(N)?)?.try_into().ok()
}

fn u16_at(bytes: &[u8], offset: usize) -> Option<usize> {
    Some(u16::from_be_bytes(be(bytes, offset)?) as usize)
}

fn u32_at(bytes: &[u8], offset: usize) -> Option<usize> {
    Some(u32::from_be_bytes(be(bytes, offset)?) as usize)
}

fn table<'a>(font: &'a [u8], tag: &[u8; 4]) -> Option<&'a [u8]> {
    let records = font.get(12..12 + 16 * u16_at(font, 4)?)?;
    for record in records.as_chunks::<16>().0 {
        if &record[..4] == tag {
            let offset = u32_at(record, 8)?;
            let size = u32_at(record, 12)?;
            return font.get(offset..offset.checked_add(size)?);
        }
    }
    None
}

#[derive(Clone, Copy, Default)]
pub(super) struct Index<'a> {
    offsets: &'a [u8],
    data: &'a [u8],
    stride: usize,
}

impl<'a> Index<'a> {
    fn read(bytes: &mut &'a [u8]) -> Option<Self> {
        let count = u16_at(bytes, 0)?;
        *bytes = bytes.get(2..)?;
        if count == 0 {
            return Some(Self::default());
        }
        let stride = usize::from(*bytes.first()?);
        if !(1..=4).contains(&stride) {
            return None;
        }
        let offsets = bytes.get(1..1 + (count + 1) * stride)?;
        let tail = bytes.get(1 + offsets.len()..)?;
        let size = Self::offset(offsets, stride, count)?;
        let (data, rest) = tail.split_at_checked(size)?;
        *bytes = rest;
        Some(Self {
            offsets,
            data,
            stride,
        })
    }

    fn offset(offsets: &[u8], stride: usize, index: usize) -> Option<usize> {
        let digits =
            offsets.get(index.checked_mul(stride)?..index.checked_add(1)?.checked_mul(stride)?)?;
        digits
            .iter()
            .fold(0_u32, |value, &digit| (value << 8) | u32::from(digit))
            .checked_sub(1)
            .map(|offset| offset as usize)
    }

    pub(super) fn len(self) -> usize {
        self.offsets
            .chunks_exact(self.stride.max(1))
            .len()
            .saturating_sub(1)
    }

    pub(super) fn get(self, index: usize) -> Option<&'a [u8]> {
        let start = Self::offset(self.offsets, self.stride, index)?;
        let end = Self::offset(self.offsets, self.stride, index.checked_add(1)?)?;
        self.data.get(start..end)
    }
}

// The embedded CID-keyed face needs only these offsets from the CFF1 dictionaries.
#[derive(Default)]
struct Dict {
    char_strings: Option<usize>,
    fd_array: Option<usize>,
    fd_select: Option<usize>,
    private: Option<(usize, usize)>,
    subrs: Option<usize>,
}

impl Dict {
    fn read(mut data: &[u8]) -> Option<Self> {
        let mut dict = Self::default();
        let mut operands = Vec::new();
        while let Some((&op, rest)) = data.split_first() {
            data = rest;
            match op {
                28 => {
                    operands.push(i16::from_be_bytes(be(data, 0)?) as i32);
                    data = data.get(2..)?;
                }
                29 => {
                    operands.push(i32::from_be_bytes(be(data, 0)?));
                    data = data.get(4..)?;
                }
                30 => {
                    let end = data
                        .iter()
                        .position(|byte| byte & 15 == 15 || byte >> 4 == 15)?;
                    data = data.get(end + 1..)?;
                    operands.push(0);
                }
                32..=246 => operands.push(i32::from(op) - 139),
                247..=254 => {
                    let (digit, rest) = data.split_first()?;
                    data = rest;
                    operands.push(compact_number(op, *digit));
                }
                _ => {
                    let operator = if op == 12 {
                        let (escaped, rest) = data.split_first()?;
                        data = rest;
                        0x0c00 | u16::from(*escaped)
                    } else {
                        u16::from(op)
                    };
                    let last = || usize::try_from(*operands.last()?).ok();
                    match operator {
                        17 => dict.char_strings = Some(last()?),
                        18 => {
                            let [size, offset] = operands.as_slice() else {
                                return None;
                            };
                            dict.private = Some((
                                usize::try_from(*size).ok()?,
                                usize::try_from(*offset).ok()?,
                            ));
                        }
                        19 => dict.subrs = Some(last()?),
                        0x0c24 => dict.fd_array = Some(last()?),
                        0x0c25 => dict.fd_select = Some(last()?),
                        _ => {}
                    }
                    operands.clear();
                }
            }
        }
        Some(dict)
    }
}

pub(super) fn compact_number(op: u8, digit: u8) -> i32 {
    let op = i32::from(op);
    let digit = i32::from(digit);
    if op < 251 {
        (op - 247) * 256 + digit + 108
    } else {
        -((op - 251) * 256 + digit + 108)
    }
}

enum FdSelect<'a> {
    Direct(&'a [u8]),
    Ranges(&'a [u8]),
}

impl<'a> FdSelect<'a> {
    fn read(bytes: &'a [u8], glyph_count: usize) -> Option<Self> {
        match *bytes.first()? {
            0 => Some(Self::Direct(bytes.get(1..1 + glyph_count)?)),
            3 => {
                let count = u16_at(bytes, 1)?;
                Some(Self::Ranges(bytes.get(3..3 + 3 * count)?))
            }
            _ => None,
        }
    }

    fn get(&self, glyph: usize) -> Option<usize> {
        match self {
            Self::Direct(data) => Some(usize::from(*data.get(glyph)?)),
            Self::Ranges(data) => {
                let ranges = data.as_chunks::<3>().0;
                let found = ranges.partition_point(|range| {
                    usize::from(u16::from_be_bytes([range[0], range[1]])) <= glyph
                });
                Some(usize::from(ranges.get(found.checked_sub(1)?)?[2]))
            }
        }
    }
}

struct Cff<'a> {
    chars: Index<'a>,
    global_subrs: Index<'a>,
    local_subrs: Vec<Index<'a>>,
    fd_select: FdSelect<'a>,
}

impl<'a> Cff<'a> {
    fn read(bytes: &'a [u8]) -> Option<Self> {
        if *bytes.first()? != 1 {
            return None;
        }
        let mut stream = bytes.get(usize::from(*bytes.get(2)?)..)?;
        Index::read(&mut stream)?; // Name INDEX
        let top = Dict::read(Index::read(&mut stream)?.get(0)?)?;
        Index::read(&mut stream)?; // String INDEX
        let global_subrs = Index::read(&mut stream)?;
        let chars = Index::read(&mut bytes.get(top.char_strings?..)?)?;
        let fd_select = FdSelect::read(bytes.get(top.fd_select?..)?, chars.len())?;
        let fds = Index::read(&mut bytes.get(top.fd_array?..)?)?;
        let mut local_subrs = Vec::with_capacity(fds.len());
        for fd in 0..fds.len() {
            let dict = Dict::read(fds.get(fd)?)?;
            let mut subrs = Index::default();
            if let Some((size, offset)) = dict.private {
                let private = Dict::read(bytes.get(offset..offset.checked_add(size)?)?)?;
                if let Some(relative) = private.subrs {
                    subrs = Index::read(&mut bytes.get(offset.checked_add(relative)?..)?)?;
                }
            }
            local_subrs.push(subrs);
        }
        Some(Self {
            chars,
            global_subrs,
            local_subrs,
            fd_select,
        })
    }
}

pub(super) struct Face<'a> {
    cmap: &'a [[u8; 12]],
    hmtx: &'a [u8],
    glyph_count: usize,
    metric_count: usize,
    pub(super) em: f32,
    cff: Cff<'a>,
}

impl<'a> Face<'a> {
    pub(super) fn parse(bytes: &'a [u8]) -> Option<Self> {
        if bytes.get(..4)? != b"OTTO" {
            return None;
        }
        let cmap = table(bytes, b"cmap")?;
        let mut groups = None;
        for record in cmap.get(4..4 + 8 * u16_at(cmap, 2)?)?.as_chunks::<8>().0 {
            let platform = u16_at(record, 0)?;
            let encoding = u16_at(record, 2)?;
            if platform == 0 || (platform == 3 && encoding == 10) {
                let subtable = cmap.get(u32_at(record, 4)?..)?;
                if u16_at(subtable, 0)? == 12 {
                    let data = subtable.get(
                        16..16_usize.checked_add(12_usize.checked_mul(u32_at(subtable, 12)?)?)?,
                    )?;
                    groups = Some(data.as_chunks::<12>().0);
                    break;
                }
            }
        }
        let hhea = table(bytes, b"hhea")?;
        let glyph_count = u16_at(table(bytes, b"maxp")?, 4)?;
        let metric_count = u16_at(hhea, 34)?;
        let em = u16_at(table(bytes, b"head")?, 18)? as f32;
        if metric_count == 0 || metric_count > glyph_count || em == 0.0 {
            return None;
        }
        Some(Self {
            cmap: groups?,
            hmtx: table(bytes, b"hmtx")?,
            glyph_count,
            metric_count,
            em,
            cff: Cff::read(table(bytes, b"CFF ")?)?,
        })
    }

    pub(super) fn glyph(&self, character: char) -> Option<usize> {
        let scalar = character as usize;
        let index = self
            .cmap
            .partition_point(|range| u32_at(range, 4).is_some_and(|end| end < scalar));
        let range = self.cmap.get(index)?;
        let glyph = u32_at(range, 8)?.checked_add(scalar.checked_sub(u32_at(range, 0)?)?)?;
        (glyph != 0 && glyph < self.glyph_count).then_some(glyph)
    }

    pub(super) fn advance(&self, glyph: usize) -> Option<f32> {
        Some(u16_at(self.hmtx, 4 * glyph.min(self.metric_count - 1))? as f32 / self.em)
    }

    #[cfg(test)]
    pub(super) fn cmap_ranges(&self) -> impl Iterator<Item = std::ops::RangeInclusive<u32>> + '_ {
        self.cmap.iter().map(|range| {
            u32::from_be_bytes(range[..4].try_into().unwrap())
                ..=u32::from_be_bytes(range[4..8].try_into().unwrap())
        })
    }

    pub(super) fn outline(&self, glyph: usize, pixels_per_em: f32) -> Option<Outline> {
        let local = *self.cff.local_subrs.get(self.cff.fd_select.get(glyph)?)?;
        Type2::new(local, self.cff.global_subrs, pixels_per_em / self.em)
            .draw(self.cff.chars.get(glyph)?)
    }
}
