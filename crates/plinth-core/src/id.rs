use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SpaceId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ItemId(pub u64);

/// A tab group: the spaces whose titles share one title bar (D45). Only its
/// members name it, so it exists while two of them do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct GroupId(pub u64);

/// A named desktop page on a monitor (ROADMAP F-12, D40).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PageId(pub u64);

impl std::fmt::Display for SpaceId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "space#{}", self.0)
    }
}

impl std::fmt::Display for ItemId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "item#{}", self.0)
    }
}

impl std::fmt::Display for PageId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "page#{}", self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
    struct Ids {
        space: SpaceId,
        item: ItemId,
        group: GroupId,
        page: PageId,
    }

    #[test]
    fn display_formats_each_id_with_its_kind_prefix() {
        assert_eq!(SpaceId(7).to_string(), "space#7");
        assert_eq!(ItemId(0).to_string(), "item#0");
        assert_eq!(PageId(42).to_string(), "page#42");
    }

    #[test]
    fn ids_serialize_transparently_as_integers_and_order_by_value() {
        let ids = Ids {
            space: SpaceId(3),
            item: ItemId(12),
            group: GroupId(5),
            page: PageId(9),
        };
        let encoded = toml::to_string(&ids).expect("serialize ids");
        assert_eq!(encoded, "space = 3\nitem = 12\ngroup = 5\npage = 9\n");
        let decoded: Ids = toml::from_str(&encoded).expect("deserialize ids");
        assert_eq!(decoded, ids);

        assert!(SpaceId(1) < SpaceId(2));
        assert!(ItemId(1) < ItemId(2));
        assert!(GroupId(1) < GroupId(2));
        assert!(PageId(1) < PageId(2));
    }
}
