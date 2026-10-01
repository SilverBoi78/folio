//! Identifiers. Everything uses UUIDv7: sortable by creation time and unique across devices.

/// A new UUIDv7 in its standard hyphenated form.
pub fn new_id() -> String {
    uuid::Uuid::now_v7().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique_and_sortable() {
        let a = new_id();
        let b = new_id();
        assert_ne!(a, b);
        assert!(a < b, "UUIDv7 ids should sort by creation time");
    }
}
