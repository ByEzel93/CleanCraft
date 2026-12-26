//! The notes Windows keeps in its Recycle Bin: beside each thing, called `$RABC123.txt` there, lies `$IABC123.txt` with
//! the place it came from.

/// Where a thing was before it was thrown away.
pub fn thrown_from(note: &[u8]) -> Option<String> {
    let number = |at: usize, len: usize| note.get(at..at + len).map(|b| b.iter().rev().fold(0_u64, |all, byte| all << 8 | u64::from(*byte)));
    // Its version, a size and a date of eight bytes each come first.
    let text = match number(0, 8)? {
        // Always the same length, filled up with zeros.
        1 => note.get(24..)?,
        2 => note.get(28..)?.get(..usize::try_from(number(24, 4)?).ok()?.checked_mul(2)?)?,
        _ => return None,
    };
    let letters: Vec<u16> = text.as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b)).take_while(|c| *c != 0).collect();
    String::from_utf16(&letters).ok().filter(|path| !path.is_empty())
}

/// The last name in a path of Windows, on whatever system it is read.
pub fn name_in(path: &str) -> &str {
    path.trim_end_matches('\\').rsplit('\\').next().unwrap_or(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wide(text: &str) -> Vec<u8> {
        text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
    }

    #[test]
    fn notes_of_both_kinds_are_read() {
        let path = r"C:\Users\me\Downloads\çöp 1.txt";
        let head = |version: u8| [&[version, 0, 0, 0, 0, 0, 0, 0][..], &[7; 16]].concat();
        let length = u32::try_from(path.encode_utf16().count() + 1).unwrap();
        let new = [head(2), length.to_le_bytes().to_vec(), wide(path)].concat();
        let old = [head(1), wide(path), vec![0; 400]].concat();
        assert_eq!(thrown_from(&new).as_deref(), Some(path));
        assert_eq!(thrown_from(&old).as_deref(), Some(path));
        assert_eq!(name_in(path), "çöp 1.txt");
        assert_eq!(name_in(r"D:\old\"), "old");
        // Cut off, of a kind nobody knows, or empty.
        let endless = [head(2), u32::MAX.to_le_bytes().to_vec(), wide(path)].concat();
        for bad in [&new[..40], &endless, &[head(3), wide(path)].concat(), &[], &head(1)] {
            assert_eq!(thrown_from(bad), None);
        }
    }
}
