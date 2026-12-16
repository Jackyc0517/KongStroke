//! A local preference, not a security decision. Keep the diagnostic wire format stable.
use windows::{
    Win32::System::Variant::{VARIANT, VT_I4, VariantClear},
    core::{GUID, Result},
};

pub(crate) const SHARED_MODE: GUID = GUID::from_u128(0xbe3c52c8_f7be_4ee5_9c9d_e899858d1608);
const BASE: i32 = 0x4b53_0020;

#[allow(dead_code)] // Only the standalone publisher encodes; the TIP only reads.
pub(crate) fn encode(choice: u32) -> VARIANT {
    let mut value = VARIANT::default();
    let data = unsafe { &mut *value.Anonymous.Anonymous };
    data.vt = VT_I4;
    data.Anonymous.lVal = BASE + if choice <= 3 { choice as i32 } else { 0 };
    value
}

pub(crate) fn decode(mut value: VARIANT) -> Result<Option<u32>> {
    let data = unsafe { &value.Anonymous.Anonymous };
    let decoded = if data.vt == VT_I4 {
        let raw = unsafe { data.Anonymous.lVal };
        (BASE..=BASE + 3)
            .contains(&raw)
            .then(|| (raw - BASE) as u32)
    } else {
        None
    };
    unsafe {
        VariantClear(&mut value)?;
    }
    Ok(decoded)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_tagged_i4_choices() -> Result<()> {
        for choice in 0..=3 {
            assert_eq!(decode(encode(choice))?, Some(choice));
        }
        assert_eq!(decode(encode(4))?, Some(0));
        assert_eq!(decode(VARIANT::default())?, None);
        for raw in [0, 1, BASE - 1, BASE + 4, i32::MIN] {
            let mut value = encode(0);
            unsafe {
                (&mut *value.Anonymous.Anonymous).Anonymous.lVal = raw;
            }
            assert_eq!(decode(value)?, None);
        }
        Ok(())
    }
}
