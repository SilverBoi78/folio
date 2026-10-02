use std::sync::Arc;

use yrs::encoding::read::Read;
use yrs::encoding::write::Write;
use yrs::sync::awareness::AwarenessUpdateEntry;
use yrs::sync::{AwarenessUpdate, Message};
use yrs::updates::decoder::{Decode, DecoderV1};
use yrs::updates::encoder::{Encode, Encoder, EncoderV1};

pub const MSG_UNSUBSCRIBE: u8 = 100;
pub const MSG_SAVED: u8 = 101;

pub const DENIED_NOT_A_MEMBER: &str = "not-a-member";
pub const DENIED_READ_ONLY: &str = "read-only";
pub const DENIED_BAD_DOC: &str = "bad-doc";

pub const MAX_DOC_NAME_LEN: usize = 160;

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DocKey {
    pub workspace: String,
    pub doc: String,
}

impl DocKey {
    pub fn new(workspace: impl Into<String>, doc: impl Into<String>) -> Option<Self> {
        let key = Self {
            workspace: workspace.into(),
            doc: doc.into(),
        };
        (is_id(&key.workspace) && is_id(&key.doc)).then_some(key)
    }

    pub fn parse(name: &str) -> Option<Self> {
        let (workspace, doc) = name.split_once('/')?;
        Self::new(workspace, doc)
    }

    pub fn name(&self) -> String {
        format!("{}/{}", self.workspace, self.doc)
    }
}

fn is_id(s: &str) -> bool {
    (1..=64).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub doc: String,
    pub message: Message,
}

#[derive(Debug, thiserror::Error)]
pub enum FrameError {
    #[error("malformed frame: {0}")]
    Malformed(#[from] yrs::encoding::read::Error),
    #[error("document name is too long")]
    NameTooLong,
}

impl Frame {
    pub fn new(doc: impl Into<String>, message: Message) -> Self {
        Self {
            doc: doc.into(),
            message,
        }
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut encoder = EncoderV1::new();
        encoder.write_string(&self.doc);
        self.message.encode(&mut encoder);
        encoder.to_vec()
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, FrameError> {
        let mut decoder = DecoderV1::from(bytes);
        let doc = decoder.read_string()?;
        if doc.len() > MAX_DOC_NAME_LEN {
            return Err(FrameError::NameTooLong);
        }
        let doc = doc.to_owned();
        let message = Message::decode(&mut decoder)?;
        Ok(Self { doc, message })
    }
}

pub fn awareness_removal(clients: impl IntoIterator<Item = (u64, u32)>) -> AwarenessUpdate {
    let null: Arc<str> = Arc::from("null");
    AwarenessUpdate {
        clients: clients
            .into_iter()
            .map(|(id, clock)| {
                (
                    yrs::block::ClientID::new(id),
                    AwarenessUpdateEntry {
                        clock: clock.wrapping_add(1),
                        json: null.clone(),
                    },
                )
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use yrs::sync::SyncMessage;
    use yrs::{Doc, ReadTxn, Text, Transact};

    #[test]
    fn frames_round_trip() {
        let doc = Doc::new();
        let text = doc.get_or_insert_text("t");
        text.insert(&mut doc.transact_mut(), 0, "hi");
        let sv = doc.transact().state_vector();
        let update = doc
            .transact()
            .encode_state_as_update_v1(&Default::default());

        let messages = [
            Message::Sync(SyncMessage::SyncStep1(sv)),
            Message::Sync(SyncMessage::SyncStep2(update.clone())),
            Message::Sync(SyncMessage::Update(update)),
            Message::Auth(Some(DENIED_READ_ONLY.into())),
            Message::Auth(None),
            Message::AwarenessQuery,
            Message::Awareness(awareness_removal([(7, 3)])),
            Message::Custom(MSG_UNSUBSCRIBE, vec![]),
            Message::Custom(MSG_SAVED, vec![]),
        ];
        for message in messages {
            let frame = Frame::new("ws-1/doc-1", message);
            assert_eq!(Frame::decode(&frame.encode()).unwrap(), frame);
        }
    }

    #[test]
    fn the_message_after_the_name_is_plain_y_protocols() {
        let frame = Frame::new("a/b", Message::Sync(SyncMessage::Update(vec![0, 0])));
        let bytes = frame.encode();
        assert_eq!(bytes, [3, b'a', b'/', b'b', 0, 2, 2, 0, 0]);
    }

    #[test]
    fn removal_bumps_the_clock_and_clears_the_state() {
        let update = awareness_removal([(42, u32::MAX), (7, 1)]);
        let entry = &update.clients[&yrs::block::ClientID::new(7)];
        assert_eq!(entry.clock, 2);
        assert_eq!(&*entry.json, "null");
        assert_eq!(update.clients[&yrs::block::ClientID::new(42)].clock, 0);
    }

    #[test]
    fn rejects_garbage_and_long_names() {
        assert!(Frame::decode(&[0xff, 0xff, 0xff]).is_err());
        assert!(Frame::decode(&[]).is_err());
        let long = Frame::new("x".repeat(MAX_DOC_NAME_LEN + 1), Message::AwarenessQuery);
        assert!(matches!(
            Frame::decode(&long.encode()),
            Err(FrameError::NameTooLong)
        ));
    }

    #[test]
    fn doc_keys() {
        let key = DocKey::parse("0199a0c4-0000-7000-8000-000000000001/page_2").unwrap();
        assert_eq!(key.workspace, "0199a0c4-0000-7000-8000-000000000001");
        assert_eq!(key.doc, "page_2");
        assert_eq!(DocKey::parse(&key.name()), Some(key));
        for bad in [
            "",
            "a",
            "a/",
            "/b",
            "a/b/c",
            "a/../b",
            "a b/c",
            &format!("{}/b", "x".repeat(65)),
        ] {
            assert_eq!(DocKey::parse(bad), None, "{bad}");
        }
    }
}
