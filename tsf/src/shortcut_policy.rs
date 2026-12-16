// Win32 ERROR_ACCESS_DENIED (the registry API returns an LSTATUS, not an HRESULT).
const ACCESS_DENIED: i32 = 5;

pub(crate) fn effective(registry: Result<u32, i32>, shared: impl FnOnce() -> Option<u32>) -> u32 {
    match registry {
        Ok(value) => value,
        Err(ACCESS_DENIED) => shared().unwrap_or_default(),
        Err(_) => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn denied_registry_read_uses_the_current_shared_choice_if_available() {
        assert_eq!(effective(Err(5), || Some(1)), 1);
        assert_eq!(effective(Err(5), || Some(2)), 2);
        assert_eq!(effective(Err(5), || Some(0)), 0);
        assert_eq!(effective(Err(5), || None), 0);
    }

    #[test]
    fn successful_reads_and_other_errors_do_not_consult_the_compartment() {
        let forbidden = || panic!("must not read the TSF compartment");
        assert_eq!(effective(Ok(3), forbidden), 3);
        assert_eq!(effective(Ok(0), forbidden), 0);
        for error in [2, 3, 13, 1630] {
            assert_eq!(effective(Err(error), forbidden), 0);
        }
    }
}
